//! Selecting, moving, resizing and restyling finished annotations in the Preview Editor.
//!
//! Every finished annotation stays an object. The newest one is selected right away so it can be
//! adjusted without switching tools; the Select tool reaches everything else.

use super::view::is_error_message;
use skyfsnap_domain::annotation::{AnnotationShape, ToolKind, PALETTE_COLORS};
use skyfsnap_domain::geometry::{Point, Rect};
use skyfsnap_domain::i18n::tr;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, IDC_ARROW, IDC_CROSS, IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENWSE,
};

use super::{
    auto_sync_clipboard, client_to_image_point_clamped, compute_viewport, effective_badge_radius,
    effective_blur_block, effective_highlight_width, refresh_display_bitmap, sheet, text_layout,
    ActiveTextInput, EditorState, MAX_STROKE, MIN_STROKE, TIMER_RESTYLE,
};

/// Grab distance around lines and handles, in screen DIPs.
const GRAB: f32 = 7.0;
const HANDLE_GRAB: f32 = 10.0;
/// Pointer travel before a press turns into a drag, so clicks never nudge objects.
const DRAG_START: f32 = 3.0;
/// Consecutive nudges and size changes closer than this become one undo step.
const RESTYLE_PAUSE_MS: u32 = 350;

struct ObjectDrag {
    index: usize,
    handle: Option<usize>,
    grab: Point,
    before: AnnotationShape,
    bounds: Rect,
    moved: bool,
}

#[derive(Default)]
pub(super) struct Selection {
    index: Option<usize>,
    /// The user clicked the object, as opposed to it being selected because it was just drawn.
    /// Only then do color and size controls change it rather than the next drawing.
    picked: bool,
    drag: Option<ObjectDrag>,
    /// Shape before a burst of nudges or size changes that is not in the undo history yet.
    restyle: Option<(usize, AnnotationShape)>,
}

fn is_blur(shape: &AnnotationShape) -> bool {
    matches!(shape, AnnotationShape::Blur { .. })
}

fn invalidate(hwnd: HWND) {
    let _ = unsafe { InvalidateRect(hwnd, None, false) };
}

impl EditorState {
    pub(super) fn selected_shape(&self) -> Option<(&AnnotationShape, Rect)> {
        let shape = self.canvas.shapes().get(self.selection.index?)?;
        Some((shape, self.object_bounds(shape)))
    }

    pub(super) fn is_dragging_object(&self) -> bool {
        self.selection.drag.is_some()
    }

    pub(super) fn is_picked(&self) -> bool {
        self.selection.picked && self.selection.index.is_some()
    }

    pub(super) fn deselect(&mut self) {
        self.selection.index = None;
        self.selection.picked = false;
    }

    /// Let color and size controls act on the current selection.
    pub(super) fn pick_selected(&mut self) {
        self.selection.picked = self.selection.index.is_some();
    }

    /// Select the annotation that was just added on top.
    pub(super) fn select_newest(&mut self) {
        self.selection.index = self.canvas.shapes().len().checked_sub(1);
        self.selection.picked = false;
        self.hint_movable();
    }

    fn hint_movable(&mut self) {
        if !is_error_message(&self.status_message) {
            self.status_message = tr(
                "Đã sao chép. Kéo hình để di chuyển, Delete để xóa",
                "Copied. Drag the object to move it, Delete to remove",
            )
            .to_string();
        }
    }

    /// Extent in image pixels; text is measured exactly the way it is painted.
    fn object_bounds(&self, shape: &AnnotationShape) -> Rect {
        if let Some(bounds) = shape.bounds() {
            return bounds;
        }
        let AnnotationShape::Text {
            position,
            text,
            font_size,
            ..
        } = shape
        else {
            return Rect::default();
        };
        let size = *font_size;
        let room =
            (self.base_image.width() as f32 - position.x as f32 - size * 0.8).max(size * 4.0);
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Ok(layout) = text_layout(
            &self.gfx.ui.dwrite,
            &self.gfx.font_subtitle,
            text,
            size,
            room,
        ) {
            let _ = unsafe { layout.GetMetrics(&mut m) };
        }
        Rect::new(
            position.x,
            position.y,
            (m.widthIncludingTrailingWhitespace + size * 0.8).ceil() as u32,
            (m.height + size * 0.4).ceil() as u32,
        )
    }

    /// Image position under the pointer, also slightly outside the image where handles may stick out.
    fn pointer(&self, cx: f32, cy: f32) -> Option<(Point, f32)> {
        let area = sheet(self.client_w, self.client_h);
        if cx < area.left || cx > area.right || cy < area.top || cy > area.bottom {
            return None;
        }
        let vp = compute_viewport(self);
        let p = Point {
            x: ((cx - vp.dst.left) / vp.scale).round() as i32,
            y: ((cy - vp.dst.top) / vp.scale).round() as i32,
        };
        Some((p, vp.scale))
    }

    fn handle_at(&self, p: Point, scale: f32) -> Option<usize> {
        let (shape, bounds) = self.selected_shape()?;
        let reach = HANDLE_GRAB / scale;
        shape
            .handles(bounds)
            .iter()
            .position(|h| ((h.x - p.x) as f32).hypot((h.y - p.y) as f32) <= reach)
    }

    fn object_at(&self, p: Point, scale: f32) -> Option<usize> {
        let shapes = self.canvas.shapes();
        // Handwriting often starts on top of earlier strokes; the pen must keep writing there.
        let reachable = |s: &AnnotationShape| {
            self.active_tool != ToolKind::Freehand || !matches!(s, AnnotationShape::Freehand { .. })
        };
        let hit =
            |s: &AnnotationShape| reachable(s) && s.is_hit(self.object_bounds(s), p, GRAB / scale);
        if let Some(i) = self.selection.index {
            if shapes.get(i).is_some_and(hit) {
                return Some(i);
            }
        }
        shapes.iter().rposition(hit).or_else(|| {
            // The Select tool also takes boxes by their empty inside.
            (self.active_tool == ToolKind::Select)
                .then(|| {
                    shapes
                        .iter()
                        .rposition(|s| self.object_bounds(s).contains(p))
                })
                .flatten()
        })
    }

    /// Mouse cursor for the canvas, or `None` outside of it.
    pub(super) fn canvas_cursor(&self, cx: f32, cy: f32) -> Option<PCWSTR> {
        let (p, scale) = self.pointer(cx, cy)?;
        if let Some(handle) = self.handle_at(p, scale) {
            let (shape, bounds) = self.selected_shape()?;
            return Some(match shape {
                AnnotationShape::Arrow { .. } => IDC_CROSS,
                _ if shape.handles(bounds).len() == 1 || handle % 2 == 0 => IDC_SIZENWSE,
                _ => IDC_SIZENESW,
            });
        }
        if self.object_at(p, scale).is_some() {
            return Some(IDC_SIZEALL);
        }
        let inside = p.x >= 0
            && p.y >= 0
            && p.x < self.base_image.width() as i32
            && p.y < self.base_image.height() as i32;
        Some(if inside && self.active_tool != ToolKind::Select {
            IDC_CROSS
        } else {
            IDC_ARROW
        })
    }

    /// Start dragging whatever is under the pointer. Returns `false` if there is nothing to grab.
    pub(super) fn press_object(&mut self, hwnd: HWND, cx: f32, cy: f32, double: bool) -> bool {
        let Some((p, scale)) = self.pointer(cx, cy) else {
            return false;
        };
        let handle = self.handle_at(p, scale);
        let index = match handle {
            Some(_) => self.selection.index,
            None => self.object_at(p, scale),
        };
        let Some((index, before)) =
            index.and_then(|i| Some((i, self.canvas.shapes().get(i)?.clone())))
        else {
            self.deselect();
            return false;
        };
        self.selection.index = Some(index);
        self.selection.picked = true;
        self.adopt_style(&before);
        if double && matches!(before, AnnotationShape::Text { .. }) {
            self.edit_text(index);
            return true;
        }
        self.selection.drag = Some(ObjectDrag {
            index,
            handle,
            grab: p,
            bounds: self.object_bounds(&before),
            before,
            moved: false,
        });
        self.status_message = tr(
            "Kéo để di chuyển, kéo chấm tròn để đổi cỡ, Delete để xóa",
            "Drag to move, drag a round handle to resize, Delete to remove",
        )
        .to_string();
        unsafe { SetCapture(hwnd) };
        true
    }

    /// Follow the pointer. Returns `false` when no object is being dragged.
    pub(super) fn drag_object(&mut self, hwnd: HWND, cx: f32, cy: f32) -> bool {
        let vp = compute_viewport(self);
        // Clamping the pointer keeps the grabbed spot, hence the object, within reach.
        let (w, h) = (self.base_image.width(), self.base_image.height());
        let p = client_to_image_point_clamped(&vp, cx, cy, w, h);
        let Some(drag) = &mut self.selection.drag else {
            return false;
        };
        let (dx, dy) = (p.x - drag.grab.x, p.y - drag.grab.y);
        if !drag.moved && (dx as f32).hypot(dy as f32) * vp.scale < DRAG_START {
            return true;
        }
        drag.moved = true;
        let shape = match drag.handle {
            Some(i) => drag.before.with_handle_at(drag.bounds, i, p),
            None => drag.before.translated(dx, dy),
        };
        let index = drag.index;
        self.show_live(index, shape);
        invalidate(hwnd);
        true
    }

    /// Finish a drag. Returns `false` when no object was being dragged.
    pub(super) fn release_object(&mut self, hwnd: HWND) -> bool {
        let Some(drag) = self.selection.drag.take() else {
            return false;
        };
        let _ = unsafe { ReleaseCapture() };
        if drag.moved {
            self.canvas.commit_live(drag.index, drag.before);
            auto_sync_clipboard(self);
        } else if self.active_tool == ToolKind::Text
            && matches!(drag.before, AnnotationShape::Text { .. })
        {
            self.edit_text(drag.index);
        }
        invalidate(hwnd);
        true
    }

    pub(super) fn cancel_object_drag(&mut self, hwnd: HWND) {
        if let Some(drag) = self.selection.drag.take() {
            let _ = unsafe { ReleaseCapture() };
            self.show_live(drag.index, drag.before);
            invalidate(hwnd);
        }
    }

    fn show_live(&mut self, index: usize, shape: AnnotationShape) {
        let blur = is_blur(&shape);
        self.canvas.set_live(index, shape);
        if blur {
            refresh_display_bitmap(self);
        }
    }

    fn edit_text(&mut self, index: usize) {
        if let Some(AnnotationShape::Text {
            position,
            text,
            color,
            font_size,
            ..
        }) = self.canvas.shapes().get(index)
        {
            self.active_text = Some(ActiveTextInput {
                position: *position,
                text: text.clone(),
                color: *color,
                font_size: *font_size,
                editing: Some(index),
            });
            self.deselect();
            self.status_message = tr(
                "Đang sửa chữ. Enter để xong, Esc để hủy",
                "Editing text. Enter to finish, Esc to cancel",
            )
            .to_string();
        }
    }

    pub(super) fn select(&mut self, index: usize) {
        self.selection.index = Some(index);
        self.selection.picked = false;
    }

    pub(super) fn delete_selected(&mut self) -> bool {
        self.flush_restyle();
        let Some(index) = self.selection.index else {
            return false;
        };
        self.deselect();
        if !self.canvas.remove(index) {
            return false;
        }
        refresh_display_bitmap(self);
        auto_sync_clipboard(self);
        if !is_error_message(&self.status_message) {
            self.status_message = tr(
                "Đã xóa, bấm Ctrl+Z để lấy lại",
                "Deleted, press Ctrl+Z to bring it back",
            )
            .to_string();
        }
        true
    }

    /// Reflect the picked object in the color and size controls.
    fn adopt_style(&mut self, shape: &AnnotationShape) {
        let (color, size) = match shape {
            AnnotationShape::Freehand {
                color, thickness, ..
            }
            | AnnotationShape::Arrow {
                color, thickness, ..
            }
            | AnnotationShape::Rectangle {
                color, thickness, ..
            }
            | AnnotationShape::Ellipse {
                color, thickness, ..
            } => (Some(color), Some(*thickness)),
            AnnotationShape::Highlighter {
                color, thickness, ..
            } => (Some(color), Some(thickness / 4.5)),
            AnnotationShape::Text { color, .. } => (Some(color), None),
            AnnotationShape::StepBadge { color, radius, .. } => {
                (Some(color), Some((radius - 10.0) / 1.4))
            }
            AnnotationShape::Blur { .. } | AnnotationShape::Spotlight { .. } => (None, None),
        };
        if let Some(i) = color.and_then(|c| PALETTE_COLORS.iter().position(|p| p == c)) {
            self.active_color_idx = i;
        }
        if let Some(size) = size {
            self.stroke_width = size.round().clamp(MIN_STROKE, MAX_STROKE);
        }
    }

    /// Give the picked object the color that was just chosen.
    pub(super) fn recolor_picked(&mut self) {
        if !self.is_picked() {
            return;
        }
        let color = super::active_color(self);
        if let Some((index, mut shape)) = self.selected_copy() {
            if shape.set_color(color) {
                self.canvas.replace(index, shape);
                auto_sync_clipboard(self);
            }
        }
    }

    /// Give the picked object the stroke size that was just chosen.
    pub(super) fn resize_picked(&mut self, hwnd: HWND) {
        if !self.is_picked() {
            return;
        }
        let Some((index, mut shape)) = self.selected_copy() else {
            return;
        };
        let size = self.stroke_width;
        match &mut shape {
            AnnotationShape::Freehand { thickness, .. }
            | AnnotationShape::Arrow { thickness, .. }
            | AnnotationShape::Rectangle { thickness, .. }
            | AnnotationShape::Ellipse { thickness, .. } => *thickness = size,
            AnnotationShape::Highlighter { thickness, .. } => {
                *thickness = effective_highlight_width(size);
            }
            AnnotationShape::StepBadge { radius, .. } => *radius = effective_badge_radius(size),
            AnnotationShape::Blur { block_size, .. } => *block_size = effective_blur_block(size),
            AnnotationShape::Text { .. } | AnnotationShape::Spotlight { .. } => return,
        }
        self.restyle(hwnd, index, shape);
    }

    /// Move the selection by a few pixels. Returns `false` when nothing is selected.
    pub(super) fn nudge(&mut self, hwnd: HWND, dx: i32, dy: i32) -> bool {
        let Some((index, shape)) = self.selected_copy() else {
            return false;
        };
        self.restyle(hwnd, index, shape.translated(dx, dy));
        true
    }

    fn selected_copy(&self) -> Option<(usize, AnnotationShape)> {
        let index = self.selection.index?;
        Some((index, self.canvas.shapes().get(index)?.clone()))
    }

    /// Show the change now; undo history and clipboard follow once the burst of input is over.
    fn restyle(&mut self, hwnd: HWND, index: usize, shape: AnnotationShape) {
        if self
            .selection
            .restyle
            .as_ref()
            .is_none_or(|(i, _)| *i != index)
        {
            self.flush_restyle();
            if let Some(before) = self.canvas.shapes().get(index) {
                self.selection.restyle = Some((index, before.clone()));
            }
        }
        self.show_live(index, shape);
        unsafe { SetTimer(hwnd, TIMER_RESTYLE, RESTYLE_PAUSE_MS, None) };
        invalidate(hwnd);
    }

    pub(super) fn flush_restyle(&mut self) {
        if let Some((index, before)) = self.selection.restyle.take() {
            self.canvas.commit_live(index, before);
            auto_sync_clipboard(self);
        }
    }

    pub(super) fn on_restyle_timer(&mut self, hwnd: HWND) {
        let _ = unsafe { KillTimer(hwnd, TIMER_RESTYLE) };
        self.flush_restyle();
        invalidate(hwnd);
    }
}
