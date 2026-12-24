//! Layout and Direct2D painting for the Preview & Annotation Editor chrome.
//!
//! `layout` is the single source of control geometry: input handling and painting both read it.
//! Tools live in a labelled rail on the left, actions on top, and drawing options at the bottom,
//! so the screenshot sits on its own sheet in the middle. The violet-to-pink accent matches the
//! capture overlay the user has just come from.

use skyfsnap_domain::annotation::{AnnotationShape, ToolKind, PALETTE_COLORS};
use skyfsnap_domain::beautifier::BackgroundPreset;
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::i18n::tr;
use skyfsnap_domain::settings::AppTheme;
use windows::core::{w, HSTRING};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1HwndRenderTarget, ID2D1LinearGradientBrush, ID2D1SolidColorBrush,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_METRICS,
};

use super::{
    active_color, compute_viewport, paint_image, slider_thumb_x, EditorState, ToolbarHit,
    TOOLBAR_TOOLS,
};
use crate::backdrop_d2d::backdrop_brush;
use crate::settings_view::{chrome_rgb, color, inset, make_font, pick_font, rect, solid};

pub(super) const TOP_H: f32 = 52.0;
pub(super) const RAIL_W: f32 = 148.0;
pub(super) const BOTTOM_H: f32 = 56.0;
/// Breathing room between the canvas sheet and the screenshot.
pub(super) const CANVAS_PAD: f32 = 24.0;
/// Smallest client area (DIPs) in which every control still fits.
pub(super) const MIN_CLIENT: (f32, f32) = (860.0, 470.0);
const SHEET_RIGHT: f32 = 12.0;
const TOOL_H: f32 = 34.0;
const RAIL_GAP: f32 = 13.0;

const ACCENT_FROM: u32 = 0x8B5CF6;
const ACCENT_TO: u32 = 0xEC4899;

type Drawn<T> = windows::core::Result<T>;

// --- Layout -------------------------------------------------------------------------------------

/// Sheet the screenshot rests on; everything outside it is chrome.
pub(super) fn sheet(cw: f32, ch: f32) -> D2D_RECT_F {
    rect(
        RAIL_W,
        TOP_H,
        (cw - SHEET_RIGHT).max(RAIL_W + 1.0),
        (ch - BOTTOM_H).max(TOP_H + 1.0),
    )
}

pub(super) fn layout(cw: f32, ch: f32) -> Vec<(D2D_RECT_F, ToolbarHit)> {
    let mut items = Vec::with_capacity(36);

    // Top bar: new captures on the left, output actions on the right.
    let (y0, y1) = (9.0, 43.0);
    let mut x = 14.0;
    for (hit, w) in [
        (ToolbarHit::NewCapture, 108.0),
        (ToolbarHit::SwitchRecordVideo, 80.0),
        (ToolbarHit::SwitchScrollCapture, 82.0),
        (ToolbarHit::SwitchOcr, 76.0),
    ] {
        items.push((rect(x, y0, x + w, y1), hit));
        x += w + 4.0;
    }
    let mut right = cw - SHEET_RIGHT;
    for (hit, w) in [
        (ToolbarHit::Copy, 118.0),
        (ToolbarHit::Save, 76.0),
        (ToolbarHit::Settings, 34.0),
        (ToolbarHit::Pin, 34.0),
        (ToolbarHit::Redo, 34.0),
        (ToolbarHit::Undo, 34.0),
    ] {
        items.push((rect(right - w, y0, right, y1), hit));
        right -= w + 6.0;
    }

    // Tool rail.
    let mut y = TOP_H;
    for tool in TOOLBAR_TOOLS {
        items.push((
            rect(10.0, y, RAIL_W - 10.0, y + TOOL_H),
            ToolbarHit::Tool(tool),
        ));
        y += TOOL_H;
    }
    y += RAIL_GAP;
    for hit in [ToolbarHit::SmartRedact, ToolbarHit::ScanQr] {
        items.push((rect(10.0, y, RAIL_W - 10.0, y + TOOL_H), hit));
        y += TOOL_H;
    }

    // Bottom bar: ink on the left, Showcase background on the right.
    let mid = ch - BOTTOM_H * 0.5;
    let mut x = RAIL_W;
    for idx in 0..PALETTE_COLORS.len() {
        items.push((
            rect(x, mid - 14.0, x + 28.0, mid + 14.0),
            ToolbarHit::Color(idx),
        ));
        x += 28.0;
    }
    x += 44.0; // Live nib preview sits in this gap.
    items.push((
        rect(x, mid - 16.0, x + 158.0, mid + 16.0),
        ToolbarHit::SizeSlider,
    ));
    let mut right = cw - SHEET_RIGHT;
    for idx in (0..BackgroundPreset::ALL.len()).rev() {
        items.push((
            rect(right - 29.0, mid - 14.0, right, mid + 14.0),
            ToolbarHit::BgPreset(idx),
        ));
        right -= 29.0;
    }
    right -= 6.0;
    items.push((
        rect(right - 118.0, mid - 16.0, right, mid + 16.0),
        ToolbarHit::ToggleBg,
    ));
    items
}

fn tool_index(tool: ToolKind) -> f32 {
    TOOLBAR_TOOLS.iter().position(|t| *t == tool).unwrap_or(0) as f32
}

pub(super) fn tool_name(tool: ToolKind) -> (&'static str, &'static str) {
    match tool {
        ToolKind::Select => (tr("Chọn", "Select"), "V"),
        ToolKind::Freehand => (tr("Bút vẽ", "Pen"), "P"),
        ToolKind::Highlighter => (tr("Tô sáng", "Highlight"), "H"),
        ToolKind::Arrow => (tr("Mũi tên", "Arrow"), "A"),
        ToolKind::Rectangle => (tr("Khung", "Box"), "R"),
        ToolKind::Ellipse => (tr("Hình tròn", "Ellipse"), ""),
        ToolKind::Text => (tr("Chữ", "Text"), "T"),
        ToolKind::StepBadge => (tr("Đánh số", "Number"), "N"),
        ToolKind::Blur => (tr("Làm mờ", "Blur"), "B"),
        ToolKind::Spotlight => (tr("Tiêu điểm", "Spotlight"), "S"),
    }
}

fn tooltip(hit: ToolbarHit) -> Option<&'static str> {
    Some(match hit {
        ToolbarHit::NewCapture => tr("Chụp một vùng khác", "Capture another region"),
        ToolbarHit::SwitchRecordVideo => tr("Quay video một vùng", "Record a region"),
        ToolbarHit::SwitchScrollCapture => tr("Chụp cả trang dài", "Capture a long page"),
        ToolbarHit::SwitchOcr => tr("Lấy chữ từ màn hình", "Copy text from the screen"),
        ToolbarHit::Undo => tr("Hoàn tác  ·  Ctrl+Z", "Undo  ·  Ctrl+Z"),
        ToolbarHit::Redo => tr("Làm lại  ·  Ctrl+Y", "Redo  ·  Ctrl+Y"),
        ToolbarHit::Pin => tr("Ghim ảnh lên màn hình", "Pin the image on screen"),
        ToolbarHit::Settings => tr("Cài đặt", "Settings"),
        ToolbarHit::Save => tr("Lưu thành file  ·  Ctrl+S", "Save to a file  ·  Ctrl+S"),
        ToolbarHit::Copy => tr("Sao chép ảnh  ·  Ctrl+C", "Copy the image  ·  Ctrl+C"),
        ToolbarHit::SizeSlider => tr("Độ dày nét  ·  lăn chuột", "Stroke size  ·  scroll"),
        ToolbarHit::ToggleBg => tr(
            "Bật / tắt khung nền  ·  G để đổi màu",
            "Backdrop on / off  ·  G to change color",
        ),
        ToolbarHit::BgPreset(i) => BackgroundPreset::ALL.get(i)?.display_name(),
        ToolbarHit::SmartRedact => tr(
            "Tự che email, số điện thoại, IP, khóa API",
            "Hide emails, phone numbers, IPs and API keys",
        ),
        ToolbarHit::ScanQr => tr("Đọc mã QR trong ảnh", "Read QR codes in the image"),
        ToolbarHit::Tool(_) | ToolbarHit::Color(_) => return None,
    })
}

/// Status messages carry their kind in their first words.
pub(super) fn is_error_message(message: &str) -> bool {
    message.starts_with("Lỗi") || message.starts_with("Couldn't")
}

fn is_done_message(message: &str) -> bool {
    [
        "Đã", "Copied", "Saved", "Pinned", "Deleted", "Redacted", "Canceled",
    ]
    .iter()
    .any(|start| message.starts_with(start))
}

// --- Animation ----------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Anim {
    tool: f32,
    status: f32,
    bg: f32,
}

impl Anim {
    pub(super) fn target(tool: ToolKind, status_visible: bool, bg_on: bool) -> Self {
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        Self {
            tool: tool_index(tool),
            status: flag(status_visible),
            bg: flag(bg_on),
        }
    }

    /// Advance one frame towards `to`; returns whether anything is still moving.
    pub(super) fn step(&mut self, to: Self, reduced_motion: bool) -> bool {
        if reduced_motion {
            *self = to;
            return false;
        }
        let ease = |cur: &mut f32, to: f32| {
            let d = to - *cur;
            *cur = if d.abs() < 0.004 { to } else { *cur + d * 0.3 };
        };
        ease(&mut self.tool, to.tool);
        ease(&mut self.status, to.status);
        ease(&mut self.bg, to.bg);
        *self != to
    }
}

// --- Fonts --------------------------------------------------------------------------------------

pub(super) struct UiFonts {
    pub(super) dwrite: IDWriteFactory,
    body: IDWriteTextFormat,
    button: IDWriteTextFormat,
    small: IDWriteTextFormat,
    icon: IDWriteTextFormat,
}

impl UiFonts {
    pub(super) fn new(dwrite: &IDWriteFactory) -> Drawn<Self> {
        let text = pick_font(dwrite, w!("Segoe UI Variable Text"), w!("Segoe UI"));
        let icons = pick_font(dwrite, w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets"));
        let (normal, semi) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        Ok(Self {
            body: make_font(dwrite, text, 13.0, semi, false)?,
            button: make_font(dwrite, text, 12.5, semi, true)?,
            small: make_font(dwrite, text, 12.0, normal, true)?,
            icon: make_font(dwrite, icons, 15.0, normal, true)?,
            dwrite: dwrite.clone(),
        })
    }
}

// --- Painting -----------------------------------------------------------------------------------

struct Palette {
    chrome: ID2D1SolidColorBrush,
    sheet: ID2D1SolidColorBrush,
    card: ID2D1SolidColorBrush,
    line: ID2D1SolidColorBrush,
    fg: ID2D1SolidColorBrush,
    muted: ID2D1SolidColorBrush,
    faint: ID2D1SolidColorBrush,
    accent: ID2D1SolidColorBrush,
    /// Accent on top of screenshots, independent of the theme.
    violet: ID2D1SolidColorBrush,
    white: ID2D1SolidColorBrush,
    hover: ID2D1SolidColorBrush,
    track: ID2D1SolidColorBrush,
    record: ID2D1SolidColorBrush,
    danger: ID2D1SolidColorBrush,
}

struct Cx<'a> {
    rt: &'a ID2D1HwndRenderTarget,
    f: &'a UiFonts,
    p: Palette,
    state: &'a EditorState,
}

pub(super) fn paint_editor(state: &EditorState) -> Drawn<()> {
    let rt = &state.gfx.rt;
    let dark = state.theme == AppTheme::Dark;
    let c = |light: u32, dk: u32| solid(rt, if dark { dk } else { light }, 1.0);
    let p = Palette {
        chrome: solid(rt, chrome_rgb(state.theme), 1.0)?,
        sheet: c(0xF8FBFF, 0x131C2E)?,
        card: c(0xFFFFFF, 0x1B273C)?,
        line: c(0xCFDCEC, 0x2A3953)?,
        fg: c(0x0F1C30, 0xEEF4FC)?,
        muted: c(0x54657D, 0x9FB0C9)?,
        faint: c(0xA3B1C4, 0x4C5D79)?,
        accent: c(0x7C3AED, 0xC4A7FF)?,
        violet: solid(rt, 0x7C3AED, 1.0)?,
        white: solid(rt, 0xFFFFFF, 1.0)?,
        hover: solid(rt, if dark { 0xFFFFFF } else { 0x10233F }, 0.07)?,
        track: c(0xBAC8DA, 0x43546F)?,
        record: c(0xE11D48, 0xFF6B8A)?,
        danger: c(0xC81E46, 0xFF7C98)?,
    };
    let cx = Cx {
        rt,
        f: &state.gfx.ui,
        p,
        state,
    };
    // SAFETY: Standard BeginDraw/EndDraw pair on the editor thread's own render target.
    unsafe {
        rt.BeginDraw();
        let drawn = cx.window();
        rt.EndDraw(None, None)?;
        drawn
    }
}

impl Cx<'_> {
    fn hovered(&self, hit: ToolbarHit) -> bool {
        self.state.hover == Some(hit)
    }

    fn fill(&self, r: D2D_RECT_F, radius: f32, b: &ID2D1Brush) {
        let rr = rounded(r, radius);
        unsafe { self.rt.FillRoundedRectangle(&rr, b) };
    }

    fn stroke(&self, r: D2D_RECT_F, radius: f32, b: &ID2D1Brush, w: f32) {
        let rr = rounded(r, radius);
        unsafe { self.rt.DrawRoundedRectangle(&rr, b, w, None) };
    }

    fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, b: &ID2D1Brush, w: f32) {
        let (from, to) = (D2D_POINT_2F { x: x0, y: y0 }, D2D_POINT_2F { x: x1, y: y1 });
        unsafe {
            self.rt
                .DrawLine(from, to, b, w, &self.state.gfx.round_stroke);
        }
    }

    fn dot(&self, x: f32, y: f32, radius: f32, b: &ID2D1Brush) {
        unsafe { self.rt.FillEllipse(&circle(x, y, radius), b) };
    }

    fn ring(&self, x: f32, y: f32, radius: f32, b: &ID2D1Brush, w: f32) {
        unsafe { self.rt.DrawEllipse(&circle(x, y, radius), b, w, None) };
    }

    fn text(&self, font: &IDWriteTextFormat, b: &ID2D1Brush, text: &str, r: D2D_RECT_F) {
        let wide = HSTRING::from(text);
        unsafe {
            self.rt.DrawText(
                wide.as_wide(),
                font,
                &r,
                b,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn text_width(&self, font: &IDWriteTextFormat, text: &str) -> f32 {
        let wide = HSTRING::from(text);
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(l) = self
                .f
                .dwrite
                .CreateTextLayout(wide.as_wide(), font, 2000.0, 40.0)
            {
                let _ = l.GetMetrics(&mut m);
            }
        }
        m.width
    }

    fn gradient(
        &self,
        r: D2D_RECT_F,
        from: D2D1_COLOR_F,
        to: D2D1_COLOR_F,
    ) -> Drawn<ID2D1LinearGradientBrush> {
        let stops = [(0.0, from), (1.0, to)]
            .map(|(position, color)| D2D1_GRADIENT_STOP { position, color });
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F {
                x: r.left,
                y: r.top,
            },
            endPoint: D2D_POINT_2F {
                x: r.right,
                y: r.bottom,
            },
        };
        unsafe {
            let col = self.rt.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.rt.CreateLinearGradientBrush(&props, None, &col)
        }
    }

    fn accent(&self, r: D2D_RECT_F) -> Drawn<ID2D1LinearGradientBrush> {
        self.gradient(r, color(ACCENT_FROM, 1.0), color(ACCENT_TO, 1.0))
    }

    fn window(&self) -> Drawn<()> {
        let (cw, ch) = (self.state.client_w, self.state.client_h);
        let p = &self.p;
        self.fill(rect(0.0, 0.0, cw, ch), 0.0, &p.chrome);

        let sheet = sheet(cw, ch);
        self.fill(sheet, 14.0, &p.sheet);
        self.image_shadow()?;
        // SAFETY: Called between BeginDraw and EndDraw.
        unsafe { paint_image(self.state, &p.line) };
        self.selection();
        self.stroke(sheet, 14.0, &p.line, 1.0);

        // One highlight slides between tools instead of jumping.
        let y = TOP_H + self.state.anim.tool * TOOL_H;
        let sel = rect(10.0, y + 1.0, RAIL_W - 10.0, y + TOOL_H - 1.0);
        let grad = self.accent(sel)?;
        self.fill(sel, 9.0, &grad);

        let items = layout(cw, ch);
        for (r, hit) in &items {
            self.control(*r, *hit)?;
        }
        let rail_line = TOP_H + TOOL_H * TOOLBAR_TOOLS.len() as f32 + RAIL_GAP * 0.5;
        self.line(20.0, rail_line, RAIL_W - 20.0, rail_line, &p.line, 1.0);
        self.dimensions(&items);
        self.status_pill(sheet);
        self.tip(&items);
        Ok(())
    }

    /// Lifts the bare screenshot off the sheet; Showcase mode paints its own shadow.
    fn image_shadow(&self) -> Drawn<()> {
        if self.state.beautifier.enabled {
            return Ok(());
        }
        let r = compute_viewport(self.state).dst;
        let shade = solid(self.rt, 0x0B1730, 0.045)?;
        for i in 1..=5 {
            let d = i as f32 * 2.2;
            self.fill(
                rect(r.left - d, r.top - d + 4.0, r.right + d, r.bottom + d + 4.0),
                6.0 + d,
                &shade,
            );
        }
        Ok(())
    }

    /// Frame and resize handles of the selected annotation. Never part of the exported image.
    fn selection(&self) {
        let Some((shape, b)) = self.state.selected_shape() else {
            return;
        };
        let p = &self.p;
        let vp = compute_viewport(self.state);
        let at = |x: i32, y: i32| {
            (
                vp.dst.left + x as f32 * vp.scale,
                vp.dst.top + y as f32 * vp.scale,
            )
        };
        // Accent on a white halo stays visible on any screenshot. Boxes are their own frame.
        if !matches!(
            shape,
            AnnotationShape::Arrow { .. } | AnnotationShape::Rectangle { .. }
        ) {
            let pad = match shape {
                AnnotationShape::Freehand { thickness, .. }
                | AnnotationShape::Highlighter { thickness, .. } => {
                    thickness * 0.5 * vp.scale + 4.0
                }
                _ => 0.0,
            };
            let ((l, t), (r, bottom)) = (at(b.x, b.y), at(b.right(), b.bottom()));
            let frame = rect(l - pad, t - pad, r + pad, bottom + pad);
            self.stroke(frame, 2.0, &p.white, 3.5);
            self.stroke(frame, 2.0, &p.violet, 1.5);
        }
        for h in shape.handles(b) {
            let (x, y) = at(h.x, h.y);
            self.dot(x, y, 6.5, &p.violet);
            self.dot(x, y, 4.5, &p.white);
        }
    }

    fn control(&self, r: D2D_RECT_F, hit: ToolbarHit) -> Drawn<()> {
        let p = &self.p;
        let st = self.state;
        match hit {
            ToolbarHit::NewCapture => {
                self.action(r, hit, "\u{E722}", tr("Chụp mới", "New"), &p.accent)
            }
            ToolbarHit::SwitchRecordVideo => {
                self.action(r, hit, "\u{E714}", tr("Quay", "Record"), &p.record)
            }
            ToolbarHit::SwitchScrollCapture => {
                self.action(r, hit, "\u{EC8F}", tr("Cuộn", "Scroll"), &p.muted)
            }
            ToolbarHit::SwitchOcr => self.action(r, hit, "\u{E8D2}", "OCR", &p.muted),
            ToolbarHit::Undo => self.icon_button(r, hit, "\u{E7A7}", st.canvas.can_undo()),
            ToolbarHit::Redo => self.icon_button(r, hit, "\u{E7A6}", st.canvas.can_redo()),
            ToolbarHit::Pin => self.icon_button(r, hit, "\u{E718}", true),
            ToolbarHit::Settings => self.icon_button(r, hit, "\u{E713}", true),
            ToolbarHit::Save => {
                self.fill(r, 9.0, &p.card);
                self.stroke(r, 9.0, &p.line, 1.0);
                self.action(r, hit, "\u{E74E}", tr("Lưu", "Save"), &p.muted);
            }
            ToolbarHit::Copy => {
                let grad = self.accent(r)?;
                self.fill(r, 9.0, &grad);
                if self.hovered(hit) {
                    let glow = solid(self.rt, 0xFFFFFF, 0.16)?;
                    self.fill(r, 9.0, &glow);
                }
                self.icon_label(r, "\u{E8C8}", tr("Sao chép", "Copy"), &p.white, &p.white);
            }
            ToolbarHit::Tool(tool) => self.tool(r, hit, tool),
            ToolbarHit::SmartRedact => {
                self.rail_action(r, hit, "\u{E72E}", tr("Che tự động", "Auto redact"))
            }
            ToolbarHit::ScanQr => self.rail_action(r, hit, "\u{ED14}", tr("Quét QR", "Scan QR")),
            ToolbarHit::Color(idx) => self.swatch(r, hit, idx)?,
            ToolbarHit::SizeSlider => self.slider(r)?,
            ToolbarHit::ToggleBg => self.background_switch(r, hit)?,
            ToolbarHit::BgPreset(idx) => self.preset(r, hit, idx)?,
        }
        Ok(())
    }

    fn icon_label(
        &self,
        r: D2D_RECT_F,
        glyph: &str,
        label: &str,
        icon: &ID2D1Brush,
        text: &ID2D1Brush,
    ) {
        let w = self.text_width(&self.f.body, label);
        let x = (r.left + r.right - w - 23.0) * 0.5;
        self.text(
            &self.f.icon,
            icon,
            glyph,
            rect(x, r.top, x + 17.0, r.bottom),
        );
        self.text(
            &self.f.body,
            text,
            label,
            rect(x + 23.0, r.top - 1.0, r.right, r.bottom - 1.0),
        );
    }

    fn action(&self, r: D2D_RECT_F, hit: ToolbarHit, glyph: &str, label: &str, icon: &ID2D1Brush) {
        if self.hovered(hit) {
            self.fill(r, 9.0, &self.p.hover);
        }
        self.icon_label(r, glyph, label, icon, &self.p.fg);
    }

    fn icon_button(&self, r: D2D_RECT_F, hit: ToolbarHit, glyph: &str, enabled: bool) {
        if enabled && self.hovered(hit) {
            self.fill(r, 9.0, &self.p.hover);
        }
        let b = if enabled { &self.p.fg } else { &self.p.faint };
        self.text(&self.f.icon, b, glyph, r);
    }

    fn rail_action(&self, r: D2D_RECT_F, hit: ToolbarHit, glyph: &str, label: &str) {
        if self.hovered(hit) {
            self.fill(inset(r, 1.0), 9.0, &self.p.hover);
        }
        let icon = rect(r.left + 9.0, r.top, r.left + 29.0, r.bottom);
        self.text(&self.f.icon, &self.p.accent, glyph, icon);
        self.rail_label(r, label, &self.p.fg);
    }

    fn rail_label(&self, r: D2D_RECT_F, label: &str, b: &ID2D1Brush) {
        self.text(
            &self.f.body,
            b,
            label,
            rect(r.left + 38.0, r.top - 1.0, r.right - 4.0, r.bottom - 1.0),
        );
    }

    fn tool(&self, r: D2D_RECT_F, hit: ToolbarHit, tool: ToolKind) {
        let p = &self.p;
        let active = tool == self.state.active_tool;
        if !active && self.hovered(hit) {
            self.fill(inset(r, 1.0), 9.0, &p.hover);
        }
        let ink = if active { &p.white } else { &p.fg };
        let hint = if active { &p.white } else { &p.muted };
        let (label, key) = tool_name(tool);
        self.tool_icon(tool, r.left + 19.0, (r.top + r.bottom) * 0.5, ink);
        self.rail_label(r, label, ink);
        self.text(
            &self.f.small,
            hint,
            key,
            rect(r.right - 24.0, r.top, r.right - 6.0, r.bottom),
        );
    }

    /// Icons the system font lacks (or draws ambiguously) are drawn by hand on a 16 px box.
    fn tool_icon(&self, tool: ToolKind, x: f32, y: f32, b: &ID2D1SolidColorBrush) {
        const W: f32 = 1.5;
        let glyph = |g: &str| {
            self.text(
                &self.f.icon,
                b,
                g,
                rect(x - 10.0, y - 10.0, x + 10.0, y + 10.0),
            )
        };
        match tool {
            ToolKind::Select => {
                const TIP: [(f32, f32); 8] = [
                    (-4.5, -7.0),
                    (-4.5, 5.5),
                    (-1.3, 2.6),
                    (1.2, 7.2),
                    (3.2, 6.1),
                    (0.9, 1.7),
                    (5.0, 1.2),
                    (-4.5, -7.0),
                ];
                for w in TIP.windows(2) {
                    self.line(x + w[0].0, y + w[0].1, x + w[1].0, y + w[1].1, b, W);
                }
            }
            ToolKind::Freehand => glyph("\u{E70F}"),
            ToolKind::Highlighter => glyph("\u{E7E6}"),
            ToolKind::Text => {
                self.line(x - 5.5, y - 6.0, x + 5.5, y - 6.0, b, W);
                self.line(x, y - 6.0, x, y + 6.5, b, W);
                self.line(x - 5.5, y - 6.0, x - 5.5, y - 3.5, b, W);
                self.line(x + 5.5, y - 6.0, x + 5.5, y - 3.5, b, W);
            }
            ToolKind::Arrow => {
                self.line(x - 6.0, y + 6.0, x + 6.0, y - 6.0, b, W);
                self.line(x - 1.0, y - 6.0, x + 6.0, y - 6.0, b, W);
                self.line(x + 6.0, y + 1.0, x + 6.0, y - 6.0, b, W);
            }
            ToolKind::Rectangle => self.stroke(rect(x - 7.0, y - 5.5, x + 7.0, y + 5.5), 2.0, b, W),
            ToolKind::Ellipse => self.ring(x, y, 6.5, b, W),
            ToolKind::StepBadge => {
                self.ring(x, y, 7.2, b, W);
                self.text(
                    &self.f.small,
                    b,
                    "1",
                    rect(x - 8.0, y - 8.5, x + 8.0, y + 7.5),
                );
            }
            ToolKind::Blur => {
                for i in 0..9 {
                    let (col, row) = ((i % 3) as f32, (i / 3) as f32);
                    let (l, t) = (x - 7.0 + col * 5.0, y - 7.0 + row * 5.0);
                    unsafe { b.SetOpacity(if i % 2 == 0 { 1.0 } else { 0.4 }) };
                    self.fill(rect(l, t, l + 4.0, t + 4.0), 0.8, b);
                }
                unsafe { b.SetOpacity(1.0) };
            }
            ToolKind::Spotlight => {
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let (cx, cy) = (x + 6.5 * sx, y + 6.5 * sy);
                    self.line(cx, cy, cx - 3.5 * sx, cy, b, W);
                    self.line(cx, cy, cx, cy - 3.5 * sy, b, W);
                }
                self.dot(x, y, 2.6, b);
            }
        }
    }

    fn swatch(&self, r: D2D_RECT_F, hit: ToolbarHit, idx: usize) -> Drawn<()> {
        let (x, y) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
        let fill = solid(self.rt, rgb(PALETTE_COLORS[idx]), 1.0)?;
        if idx == self.state.active_color_idx {
            self.ring(x, y, 11.5, &self.p.accent, 2.0);
            self.dot(x, y, 8.0, &fill);
        } else {
            self.dot(x, y, if self.hovered(hit) { 10.0 } else { 8.5 }, &fill);
        }
        if PALETTE_COLORS[idx] == ColorRgba::rgb(0xFF, 0xFF, 0xFF) {
            self.ring(x, y, 8.5, &self.p.track, 1.0);
        }
        Ok(())
    }

    fn slider(&self, r: D2D_RECT_F) -> Drawn<()> {
        let p = &self.p;
        let y = (r.top + r.bottom) * 0.5;
        let nib = solid(self.rt, rgb(active_color(self.state)), 1.0)?;
        // Exact-looking preview of what the pen will leave behind, inside a neutral tile.
        let tile = rect(r.left - 34.0, y - 14.0, r.left - 6.0, y + 14.0);
        self.fill(tile, 8.0, &p.track);
        self.dot(
            r.left - 20.0,
            y,
            (self.state.stroke_width * 0.5).clamp(1.0, 12.0),
            &nib,
        );

        let (l, right) = (r.left + 8.0, r.right - 36.0);
        let x = slider_thumb_x(r, self.state.stroke_width);
        self.fill(rect(l, y - 2.0, right, y + 2.0), 2.0, &p.track);
        let full = rect(l, y - 2.0, right, y + 2.0);
        let grad = self.accent(full)?;
        self.fill(rect(l, y - 2.0, x, y + 2.0), 2.0, &grad);
        let big = self.hovered(ToolbarHit::SizeSlider) || self.state.dragging_slider;
        self.dot(x, y, if big { 9.0 } else { 8.0 }, &p.accent);
        self.dot(x, y, if big { 4.5 } else { 5.5 }, &p.white);
        self.text(
            &self.f.small,
            &p.fg,
            &format!("{}px", self.state.stroke_width as u32),
            rect(r.right - 32.0, r.top, r.right, r.bottom),
        );
        Ok(())
    }

    fn background_switch(&self, r: D2D_RECT_F, hit: ToolbarHit) -> Drawn<()> {
        let p = &self.p;
        if self.hovered(hit) {
            self.fill(r, 9.0, &p.hover);
        }
        let y = (r.top + r.bottom) * 0.5;
        self.text(
            &self.f.body,
            &p.fg,
            tr("Khung nền", "Backdrop"),
            rect(r.left + 8.0, r.top - 1.0, r.right - 40.0, r.bottom - 1.0),
        );
        let t = self.state.anim.bg;
        let s = rect(r.right - 38.0, y - 9.0, r.right - 6.0, y + 9.0);
        self.fill(s, 9.0, &p.track);
        let on = self.accent(s)?;
        unsafe { on.SetOpacity(t) };
        self.fill(s, 9.0, &on);
        self.dot(s.left + 9.0 + t * 14.0, y, 6.2, &p.white);
        Ok(())
    }

    fn preset(&self, r: D2D_RECT_F, hit: ToolbarHit, idx: usize) -> Drawn<()> {
        let Some(&preset) = BackgroundPreset::ALL.get(idx) else {
            return Ok(());
        };
        let p = &self.p;
        let b = &self.state.beautifier;
        let on = b.enabled && b.preset == preset;
        let (x, y) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
        let half = if on || !self.hovered(hit) { 9.0 } else { 10.5 };
        let tile = rect(x - half, y - half, x + half, y + half);
        if preset.is_transparent() {
            self.fill(tile, 5.0, &p.white);
            let grey = solid(self.rt, 0xBFC9D8, 1.0)?;
            self.fill(rect(tile.left + 2.0, tile.top + 2.0, x, y), 1.5, &grey);
            self.fill(rect(x, y, tile.right - 2.0, tile.bottom - 2.0), 1.5, &grey);
        } else {
            let fill = backdrop_brush(self.rt, preset, &tile, 3.0, 1.0)?;
            self.fill(tile, 5.0, &fill);
        }
        if on {
            self.stroke(inset(tile, -3.0), 7.5, &p.accent, 2.0);
        } else {
            self.stroke(tile, 5.0, &p.track, 1.0);
        }
        Ok(())
    }

    /// Image size in the free middle of the top bar, when there is room for it.
    fn dimensions(&self, items: &[(D2D_RECT_F, ToolbarHit)]) {
        let edge = |hit| items.iter().find(|(_, h)| *h == hit).map(|(r, _)| *r);
        let (Some(a), Some(b)) = (edge(ToolbarHit::SwitchOcr), edge(ToolbarHit::Undo)) else {
            return;
        };
        if b.left - a.right >= 100.0 {
            let img = &self.state.base_image;
            let label = format!("{} × {}", img.width(), img.height());
            let r = rect(a.right, a.top, b.left, a.bottom);
            self.text(&self.f.small, &self.p.muted, &label, r);
        }
    }

    fn status_pill(&self, sheet: D2D_RECT_F) {
        let t = self.state.anim.status;
        let message = &self.state.status_message;
        if t < 0.02 || message.is_empty() {
            return;
        }
        let p = &self.p;
        let w =
            (self.text_width(&self.f.button, message) + 56.0).min(sheet.right - sheet.left - 24.0);
        let x = (sheet.left + sheet.right - w) * 0.5;
        // Rises from behind the bottom edge of the sheet and fades with it.
        let y = sheet.bottom - 46.0 + (1.0 - t) * 14.0;
        let is_error = is_error_message(message);
        let (glyph, tint) = if is_error {
            ("\u{E7BA}", &p.danger)
        } else if is_done_message(message) {
            ("\u{E73E}", &p.accent)
        } else {
            ("\u{E946}", &p.accent)
        };
        let fade = |o: f32| unsafe {
            for b in [&p.fg, &p.card, &p.sheet, tint] {
                b.SetOpacity(o);
            }
        };
        fade(t);
        self.fill(rect(x, y, x + w, y + 34.0), 17.0, &p.fg);
        self.dot(x + 18.0, y + 17.0, 11.0, &p.card);
        self.text(
            &self.f.icon,
            tint,
            glyph,
            rect(x + 8.0, y + 7.0, x + 28.0, y + 27.0),
        );
        self.text(
            &self.f.button,
            &p.sheet,
            message,
            rect(x + 34.0, y - 1.0, x + w - 14.0, y + 33.0),
        );
        fade(1.0);
    }

    fn tip(&self, items: &[(D2D_RECT_F, ToolbarHit)]) {
        if self.state.dragging || self.state.dragging_slider {
            return;
        }
        let Some((hit, text)) = self.state.hover.and_then(|h| Some((h, tooltip(h)?))) else {
            return;
        };
        let Some((r, _)) = items.iter().find(|(_, h)| *h == hit) else {
            return;
        };
        let w = self.text_width(&self.f.small, text) + 22.0;
        let mid = (r.left + r.right) * 0.5;
        let (x, y) = if matches!(hit, ToolbarHit::SmartRedact | ToolbarHit::ScanQr) {
            (r.right + 8.0, (r.top + r.bottom) * 0.5 - 14.0)
        } else {
            let x = (mid - w * 0.5).clamp(8.0, (self.state.client_w - w - 8.0).max(8.0));
            let below = r.top < TOP_H;
            (x, if below { r.bottom + 7.0 } else { r.top - 35.0 })
        };
        let bubble = rect(x, y, x + w, y + 28.0);
        self.fill(bubble, 7.0, &self.p.fg);
        self.text(
            &self.f.small,
            &self.p.sheet,
            text,
            rect(x, y - 1.0, x + w, y + 27.0),
        );
    }
}

fn rounded(r: D2D_RECT_F, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: r,
        radiusX: radius,
        radiusY: radius,
    }
}

fn circle(x: f32, y: f32, radius: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: D2D_POINT_2F { x, y },
        radiusX: radius,
        radiusY: radius,
    }
}

fn rgb(c: ColorRgba) -> u32 {
    (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_never_overlap_or_leave_the_window() {
        for (cw, ch) in [MIN_CLIENT, (960.0, 500.0), (2400.0, 1300.0)] {
            let items = layout(cw, ch);
            let canvas = sheet(cw, ch);
            for (i, (a, hit)) in items.iter().enumerate() {
                assert!(
                    a.left >= 0.0 && a.top >= 0.0 && a.right <= cw && a.bottom <= ch,
                    "control {i} leaves a {cw}x{ch} window"
                );
                let apart = |b: &D2D_RECT_F| {
                    a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top
                };
                assert!(apart(&canvas), "control {i} covers the canvas at {cw}x{ch}");
                for (j, (b, other)) in items.iter().enumerate().skip(i + 1) {
                    assert!(hit != other, "controls {i} and {j} do the same thing");
                    assert!(apart(b), "controls {i} and {j} overlap at {cw}x{ch}");
                }
            }
        }
    }
}
