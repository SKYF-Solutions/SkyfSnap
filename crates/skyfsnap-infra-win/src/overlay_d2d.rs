//! GPU-accelerated Direct2D + DirectWrite interactive capture overlay:
//! - Instant frozen virtual-desktop backdrop (zero flicker)
//! - Smart Window auto-highlight & 1-click capture
//! - Drag selection with Instant Copy on Release (Shift-hold to fine-tune / Ctrl+S to save)
//! - Crisp 11x11 pixel magnifier loupe + `#RRGGBB` live Color Picker (`C` to copy HEX)

use std::cell::RefCell;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::OverlayUiPort;
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::geometry::{Point, Rect};
use skyfsnap_domain::image::{find_window_at_point, CapturedDesktop, OverlaySelection, WindowInfo};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_BITMAP_PROPERTIES,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    LoadCursorW, PostQuitMessage, RegisterClassW, SetCursor, SetForegroundWindow, ShowWindow,
    TranslateMessage, UnregisterClassW, CS_HREDRAW, CS_VREDRAW, IDC_ARROW, IDC_CROSS, MSG, SW_SHOW,
    WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONDOWN, WM_SETCURSOR, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use crate::encode_wide;

const OVERLAY_CLASS: &str = "skyfSnap_OverlayD2D";

#[derive(Default)]
pub struct Win32OverlayHost;

impl Win32OverlayHost {
    pub fn new() -> Self {
        Self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OverlayMode {
    Capture,
    RecordVideo,
    ScrollCapture,
    Ocr,
}

impl OverlayMode {
    fn tag(self) -> &'static str {
        match self {
            Self::Capture => "Ảnh",
            Self::RecordVideo => "Video",
            Self::ScrollCapture => "Cuộn",
            Self::Ocr => "OCR",
        }
    }

    fn accent_rgb(self) -> (f32, f32, f32) {
        match self {
            Self::Capture => (0.01, 0.52, 0.80),       // Sky blue
            Self::RecordVideo => (0.88, 0.14, 0.28),   // Rose red
            Self::ScrollCapture => (0.35, 0.32, 0.88), // Indigo
            Self::Ocr => (0.04, 0.65, 0.45),           // Emerald
        }
    }

    fn to_selection(self, screen_rect: Rect) -> OverlaySelection {
        match self {
            Self::Capture => OverlaySelection::CopyRegion(screen_rect),
            Self::RecordVideo => OverlaySelection::RecordRegion(screen_rect),
            Self::ScrollCapture => OverlaySelection::ScrollRegion(screen_rect),
            Self::Ocr => OverlaySelection::OcrRegion(screen_rect),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TopPillHit {
    Mode(OverlayMode),
    PinClipboard,
    OpenSettings,
}

struct OverlayResources {
    render_target: ID2D1HwndRenderTarget,
    desktop_bitmap: ID2D1Bitmap,
    dim_brush: ID2D1SolidColorBrush,
    cyan_brush: ID2D1SolidColorBrush,
    white_brush: ID2D1SolidColorBrush,
    dark_hud_brush: ID2D1SolidColorBrush,
    swatch_brush: ID2D1SolidColorBrush,
    bar_bg_brush: ID2D1SolidColorBrush,
    bar_border_brush: ID2D1SolidColorBrush,
    pill_hover_brush: ID2D1SolidColorBrush,
    pill_text_brush: ID2D1SolidColorBrush,
    accent_brush: ID2D1SolidColorBrush,
    text_format: IDWriteTextFormat,
    pill_font: IDWriteTextFormat,
}

struct OverlayState<'a> {
    desktop: &'a CapturedDesktop,
    windows: &'a [WindowInfo],
    instant_copy_on_release: bool,
    mode: OverlayMode,
    mon_local: Rect,
    ui_scale: f32,
    hovered_pill: Option<TopPillHit>,
    cursor_local: Point,
    drag_start: Option<Point>,
    is_dragging: bool,
    locked_rect_local: Option<Rect>,
    hovered_window_local: Option<Rect>,
    result: OverlaySelection,
    gfx: OverlayResources,
}

thread_local! {
    static OVERLAY_PTR: RefCell<Option<*mut OverlayState<'static>>> = const { RefCell::new(None) };
}

impl OverlayUiPort for Win32OverlayHost {
    fn select_region(
        &self,
        desktop: &CapturedDesktop,
        windows: &[WindowInfo],
        instant_copy_on_release: bool,
    ) -> AppResult<OverlaySelection> {
        let class_wide = encode_wide(OVERLAY_CLASS);
        let title_wide = encode_wide("skyfSnap Capture Overlay");

        // SAFETY: Retrieves current executable HINSTANCE.
        let hmodule = unsafe { GetModuleHandleW(None) }
            .map_err(|e| ApplicationError::Overlay(format!("GetModuleHandleW: {e}")))?;
        let hinstance = HINSTANCE(hmodule.0);

        // SAFETY: Loads standard crosshair cursor.
        let cursor = unsafe { LoadCursorW(None, IDC_CROSS) }.unwrap_or_default();

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinstance,
            hCursor: cursor,
            lpszClassName: PCWSTR(class_wide.as_ptr()),
            ..Default::default()
        };

        // SAFETY: Registers temporary overlay window class; balanced by `_class_guard`.
        let atom = unsafe { RegisterClassW(&wc) };
        if atom == 0 {
            return Err(ApplicationError::Overlay(
                "RegisterClassW for overlay failed".to_string(),
            ));
        }
        let _class_guard = ClassGuard {
            class_wide: class_wide.clone(),
            hinstance,
        };

        let bounds = desktop.bounds;
        // SAFETY: Creates borderless topmost window covering the exact virtual desktop.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                PCWSTR(class_wide.as_ptr()),
                PCWSTR(title_wide.as_ptr()),
                WS_POPUP | WS_VISIBLE,
                bounds.x,
                bounds.y,
                bounds.width as i32,
                bounds.height as i32,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| ApplicationError::Overlay(format!("CreateWindowExW: {e}")))?;
        let _window_guard = WindowGuard(hwnd);

        // Read initial cursor position & active monitor so the Unified Mode Pill Bar appears
        // centered on the exact monitor where the user is working (critical on multi-monitor setups).
        let mut cursor_pt = windows::Win32::Foundation::POINT::default();
        // SAFETY: Reads current desktop cursor coordinates.
        let _ = unsafe { GetCursorPos(&mut cursor_pt) };
        let mon_local = active_monitor_local_rect(cursor_pt, bounds);
        let ui_scale = (mon_local.height as f32 / 1080.0).clamp(1.0, 1.75);

        let gfx = create_d2d_resources(hwnd, desktop, ui_scale)?;

        let cursor_local = Point {
            x: cursor_pt.x - bounds.x,
            y: cursor_pt.y - bounds.y,
        };
        let hovered_window_local = find_window_at_point(windows, cursor_pt.x, cursor_pt.y)
            .map(|r| Rect::new(r.x - bounds.x, r.y - bounds.y, r.width, r.height));

        let mut state = OverlayState {
            desktop,
            windows,
            instant_copy_on_release,
            mode: OverlayMode::Capture,
            mon_local,
            ui_scale,
            hovered_pill: None,
            cursor_local,
            drag_start: None,
            is_dragging: false,
            locked_rect_local: None,
            hovered_window_local,
            result: OverlaySelection::Cancelled,
            gfx,
        };

        let state_ptr = (&mut state as *mut OverlayState<'_>).cast::<OverlayState<'static>>();
        OVERLAY_PTR.with(|slot| *slot.borrow_mut() = Some(state_ptr));
        let _slot_guard = SlotGuard;

        // SAFETY: Activates overlay window to receive keyboard shortcuts (`Esc`, `C`, `Enter`, `Ctrl+S`).
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = InvalidateRect(hwnd, None, false);
        }

        let mut msg = MSG::default();
        // SAFETY: Runs modal overlay message loop until user selects, picks color, or cancels.
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        Ok(state.result)
    }
}

fn active_monitor_local_rect(
    cursor_pt: windows::Win32::Foundation::POINT,
    desktop_bounds: Rect,
) -> Rect {
    // SAFETY: Queries monitor bounds containing cursor; falls back to full desktop bounds.
    let hmon = unsafe { MonitorFromPoint(cursor_pt, MONITOR_DEFAULTTONEAREST) };
    if !hmon.is_invalid() {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
            let r = info.rcMonitor;
            return Rect::new(
                r.left - desktop_bounds.x,
                r.top - desktop_bounds.y,
                (r.right - r.left).max(1) as u32,
                (r.bottom - r.top).max(1) as u32,
            );
        }
    }
    Rect::new(0, 0, desktop_bounds.width, desktop_bounds.height)
}

fn create_d2d_resources(
    hwnd: HWND,
    desktop: &CapturedDesktop,
    ui_scale: f32,
) -> AppResult<OverlayResources> {
    // SAFETY: Creates Direct2D1 factory and HWND render target matching virtual desktop dimensions.
    let d2d_factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| ApplicationError::Overlay(format!("D2D1CreateFactory: {e}")))?;

    let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U {
            width: desktop.image.width(),
            height: desktop.image.height(),
        },
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };

    // SAFETY: Creates GPU HWND render target bound to our overlay window.
    let render_target = unsafe { d2d_factory.CreateHwndRenderTarget(&rt_props, &hwnd_props) }
        .map_err(|e| ApplicationError::Overlay(format!("CreateHwndRenderTarget: {e}")))?;

    let bmp_props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };

    // SAFETY: Uploads frozen BGRA desktop frame once to GPU VRAM.
    let desktop_bitmap = unsafe {
        render_target.CreateBitmap(
            D2D_SIZE_U {
                width: desktop.image.width(),
                height: desktop.image.height(),
            },
            Some(desktop.image.bgra_bytes().as_ptr().cast()),
            desktop.image.stride(),
            &bmp_props,
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateBitmap: {e}")))?;

    let dim_brush = make_brush(&render_target, 0.0, 0.0, 0.0, 0.44)?;
    let cyan_brush = make_brush(&render_target, 0.0, 0.83, 1.0, 1.0)?;
    let white_brush = make_brush(&render_target, 1.0, 1.0, 1.0, 1.0)?;
    let dark_hud_brush = make_brush(&render_target, 0.08, 0.09, 0.12, 0.90)?;
    let swatch_brush = make_brush(&render_target, 1.0, 1.0, 1.0, 1.0)?;
    let bar_bg_brush = make_brush(&render_target, 0.99, 0.995, 1.0, 0.96)?;
    let bar_border_brush = make_brush(&render_target, 0.80, 0.85, 0.91, 1.0)?;
    let pill_hover_brush = make_brush(&render_target, 0.91, 0.94, 0.98, 1.0)?;
    let pill_text_brush = make_brush(&render_target, 0.08, 0.12, 0.20, 1.0)?;
    let accent_brush = make_brush(&render_target, 0.01, 0.52, 0.80, 1.0)?;

    // SAFETY: Creates DirectWrite text format for crisp DPI-exact HUD typography.
    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|e| ApplicationError::Overlay(format!("DWriteCreateFactory: {e}")))?;
    let text_format = unsafe {
        dwrite.CreateTextFormat(
            w!("Consolas"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.0 * ui_scale,
            w!("en-us"),
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateTextFormat: {e}")))?;

    let pill_font = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            13.0 * ui_scale,
            w!("vi-vn"),
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateTextFormat pill: {e}")))?;
    let _ = unsafe { pill_font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER) };

    Ok(OverlayResources {
        render_target,
        desktop_bitmap,
        dim_brush,
        cyan_brush,
        white_brush,
        dark_hud_brush,
        swatch_brush,
        bar_bg_brush,
        bar_border_brush,
        pill_hover_brush,
        pill_text_brush,
        accent_brush,
        text_format,
        pill_font,
    })
}

fn top_bar_layout(
    state: &OverlayState<'_>,
) -> (D2D_RECT_F, Vec<(D2D_RECT_F, TopPillHit, &'static str)>) {
    let s = state.ui_scale;
    let items_spec: [(TopPillHit, &str, f32); 6] = [
        (TopPillHit::Mode(OverlayMode::Capture), "Chụp ảnh", 92.0),
        (
            TopPillHit::Mode(OverlayMode::RecordVideo),
            "Quay Video",
            104.0,
        ),
        (
            TopPillHit::Mode(OverlayMode::ScrollCapture),
            "Cuộn trang",
            100.0,
        ),
        (TopPillHit::Mode(OverlayMode::Ocr), "OCR / QR", 88.0),
        (TopPillHit::PinClipboard, "Ghim ảnh", 88.0),
        (TopPillHit::OpenSettings, "Cài đặt", 76.0),
    ];

    let gap = 6.0 * s;
    let div_extra = 12.0 * s;
    let pad_x = 10.0 * s;
    let pad_y = 7.0 * s;
    let pill_h = 34.0 * s;

    let inner_w: f32 = items_spec.iter().map(|(_, _, w)| w * s).sum::<f32>()
        + gap * (items_spec.len() as f32 - 1.0)
        + div_extra;
    let bar_w = inner_w + pad_x * 2.0;
    let bar_h = pill_h + pad_y * 2.0;

    let bar_left = state.mon_local.x as f32 + (state.mon_local.width as f32 - bar_w) * 0.5;
    let bar_top = state.mon_local.y as f32 + 18.0 * s;
    let bar_rect = D2D_RECT_F {
        left: bar_left,
        top: bar_top,
        right: bar_left + bar_w,
        bottom: bar_top + bar_h,
    };

    let mut pills = Vec::with_capacity(items_spec.len());
    let mut x = bar_left + pad_x;
    for (idx, (hit, label, base_w)) in items_spec.into_iter().enumerate() {
        if idx == 4 {
            x += div_extra;
        }
        let pw = base_w * s;
        pills.push((
            D2D_RECT_F {
                left: x,
                top: bar_top + pad_y,
                right: x + pw,
                bottom: bar_top + pad_y + pill_h,
            },
            hit,
            label,
        ));
        x += pw + gap;
    }

    (bar_rect, pills)
}

fn hit_top_bar(state: &OverlayState<'_>, pt: Point) -> (bool, Option<TopPillHit>) {
    if state.is_dragging {
        return (false, None);
    }
    let (bar_rect, pills) = top_bar_layout(state);
    let x = pt.x as f32;
    let y = pt.y as f32;
    let in_bar =
        x >= bar_rect.left && x <= bar_rect.right && y >= bar_rect.top && y <= bar_rect.bottom;
    if !in_bar {
        return (false, None);
    }
    let hit = pills
        .into_iter()
        .find(|(r, _, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
        .map(|(_, h, _)| h);
    (true, hit)
}

fn make_brush(
    rt: &ID2D1HwndRenderTarget,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) -> AppResult<ID2D1SolidColorBrush> {
    let color = D2D1_COLOR_F { r, g, b, a };
    // SAFETY: Creates solid color brush on valid render target.
    unsafe { rt.CreateSolidColorBrush(&color, None) }
        .map_err(|e| ApplicationError::Overlay(format!("CreateSolidColorBrush: {e}")))
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = OVERLAY_PTR.with(|slot| {
        let Some(ptr) = *slot.borrow() else {
            return false;
        };
        // SAFETY: `ptr` points to active `OverlayState` on `select_region` stack frame.
        let state = unsafe { &mut *ptr };

        match msg {
            WM_ERASEBKGND => true, // Prevent white flash; Direct2D paints full frame.
            WM_SETCURSOR => {
                let (in_bar, _) = hit_top_bar(state, state.cursor_local);
                let res = if in_bar { IDC_ARROW } else { IDC_CROSS };
                if let Ok(cur) = unsafe { LoadCursorW(None, res) } {
                    unsafe { SetCursor(cur) };
                    return true;
                }
                false
            }
            WM_MOUSEMOVE => {
                let pt = lparam_to_point(lparam);
                state.cursor_local = pt;
                if state.is_dragging {
                    state.hovered_pill = None;
                    if let Some(start) = state.drag_start {
                        state.locked_rect_local = Some(Rect::from_points(start, pt));
                    }
                } else {
                    let (in_bar, pill) = hit_top_bar(state, pt);
                    state.hovered_pill = pill;
                    if in_bar {
                        state.hovered_window_local = None;
                    } else if state.locked_rect_local.is_none() {
                        let sx = pt.x + state.desktop.bounds.x;
                        let sy = pt.y + state.desktop.bounds.y;
                        state.hovered_window_local = find_window_at_point(state.windows, sx, sy)
                            .map(|r| {
                                Rect::new(
                                    r.x - state.desktop.bounds.x,
                                    r.y - state.desktop.bounds.y,
                                    r.width,
                                    r.height,
                                )
                            });
                    }
                }
                // SAFETY: Triggers immediate repaint.
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_LBUTTONDOWN => {
                let pt = lparam_to_point(lparam);
                state.cursor_local = pt;
                let (in_bar, pill) = hit_top_bar(state, pt);
                if in_bar {
                    if let Some(hit) = pill {
                        match hit {
                            TopPillHit::Mode(mode) => {
                                state.mode = mode;
                                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                            }
                            TopPillHit::PinClipboard => {
                                state.result = OverlaySelection::PinClipboard;
                                let _ = unsafe { DestroyWindow(hwnd) };
                            }
                            TopPillHit::OpenSettings => {
                                state.result = OverlaySelection::OpenSettings;
                                let _ = unsafe { DestroyWindow(hwnd) };
                            }
                        }
                    }
                    return true;
                }

                state.drag_start = Some(pt);
                state.is_dragging = true;
                state.locked_rect_local = None;
                // SAFETY: Captures mouse so drag stays smooth even at screen edges.
                unsafe { SetCapture(hwnd) };
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_LBUTTONUP => {
                if !state.is_dragging {
                    return true;
                }
                state.is_dragging = false;
                // SAFETY: Releases mouse capture acquired on `WM_LBUTTONDOWN`.
                let _ = unsafe { ReleaseCapture() };

                let end = lparam_to_point(lparam);
                let start = state.drag_start.unwrap_or(end);
                let dragged = Rect::from_points(start, end);

                // Click (< 4px movement) selects the Smart Window under cursor!
                let chosen_local = if dragged.width < 4 && dragged.height < 4 {
                    state.hovered_window_local
                } else {
                    Some(dragged)
                };

                if let Some(local_rect) = chosen_local {
                    let shift_held = is_key_down(i32::from(VK_SHIFT.0));
                    if state.instant_copy_on_release && !shift_held {
                        state.result = state
                            .mode
                            .to_selection(to_screen_rect(local_rect, state.desktop.bounds));
                        // SAFETY: Completes overlay modal session.
                        let _ = unsafe { DestroyWindow(hwnd) };
                    } else {
                        state.locked_rect_local = Some(local_rect);
                        let _ = unsafe { InvalidateRect(hwnd, None, false) };
                    }
                }
                true
            }
            WM_RBUTTONDOWN => {
                state.result = OverlaySelection::Cancelled;
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                if vk == VK_ESCAPE.0 {
                    state.result = OverlaySelection::Cancelled;
                    let _ = unsafe { DestroyWindow(hwnd) };
                } else if vk == VK_RETURN.0 {
                    if let Some(r) = active_rect_local(state) {
                        state.result = state
                            .mode
                            .to_selection(to_screen_rect(r, state.desktop.bounds));
                        let _ = unsafe { DestroyWindow(hwnd) };
                    }
                } else if vk == b'1' as u16 {
                    state.mode = OverlayMode::Capture;
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                } else if vk == b'2' as u16 {
                    state.mode = OverlayMode::RecordVideo;
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                } else if vk == b'3' as u16 {
                    state.mode = OverlayMode::ScrollCapture;
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                } else if vk == b'4' as u16 {
                    state.mode = OverlayMode::Ocr;
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                } else if vk == b'C' as u16 {
                    let color = sample_cursor_color(state);
                    state.result = OverlaySelection::CopyColor(color);
                    let _ = unsafe { DestroyWindow(hwnd) };
                } else if vk == b'S' as u16 && is_key_down(i32::from(VK_CONTROL.0)) {
                    if let Some(r) = active_rect_local(state) {
                        state.result =
                            OverlaySelection::SaveRegion(to_screen_rect(r, state.desktop.bounds));
                        let _ = unsafe { DestroyWindow(hwnd) };
                    }
                }
                true
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                // SAFETY: Standard Win32 `BeginPaint`/`EndPaint` pair around Direct2D draw pass.
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                    render_overlay_frame(state);
                    let _ = EndPaint(hwnd, &ps);
                }
                true
            }
            WM_DESTROY => {
                // SAFETY: Exits the overlay modal message loop.
                unsafe { PostQuitMessage(0) };
                true
            }
            _ => false,
        }
    });

    if handled {
        LRESULT(0)
    } else {
        // SAFETY: Delegates unhandled messages to default window procedure.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

fn active_rect_local(state: &OverlayState<'_>) -> Option<Rect> {
    state.locked_rect_local.or(state.hovered_window_local)
}

fn to_screen_rect(local: Rect, desktop_bounds: Rect) -> Rect {
    Rect::new(
        local.x + desktop_bounds.x,
        local.y + desktop_bounds.y,
        local.width,
        local.height,
    )
}

fn sample_cursor_color(state: &OverlayState<'_>) -> ColorRgba {
    let cx = state.cursor_local.x.max(0) as u32;
    let cy = state.cursor_local.y.max(0) as u32;
    state
        .desktop
        .image
        .pixel_at(cx, cy)
        .unwrap_or(ColorRgba::rgb(0, 0, 0))
}

unsafe fn render_overlay_frame(state: &OverlayState<'_>) {
    let rt = &state.gfx.render_target;
    let w = state.desktop.image.width() as f32;
    let h = state.desktop.image.height() as f32;
    let full_rect = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: w,
        bottom: h,
    };

    // SAFETY: Direct2D rendering sequence inside `BeginDraw` / `EndDraw`.
    unsafe {
        rt.BeginDraw();

        // 1. Frozen desktop image
        rt.DrawBitmap(
            &state.gfx.desktop_bitmap,
            Some(&full_rect),
            1.0,
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            Some(&full_rect),
        );

        // 2. Dim outside active region (4 rects around cutout keep cutout 100% crisp)
        if let Some(sel) = active_rect_local(state).filter(|r| !r.is_empty()) {
            let l = (sel.x.max(0) as f32).min(w);
            let t = (sel.y.max(0) as f32).min(h);
            let r = (sel.right().max(0) as f32).min(w);
            let b = (sel.bottom().max(0) as f32).min(h);

            // Top, Bottom, Left, Right dim bands
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: w,
                    bottom: t,
                },
                &state.gfx.dim_brush,
            );
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: b,
                    right: w,
                    bottom: h,
                },
                &state.gfx.dim_brush,
            );
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: t,
                    right: l,
                    bottom: b,
                },
                &state.gfx.dim_brush,
            );
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: r,
                    top: t,
                    right: w,
                    bottom: b,
                },
                &state.gfx.dim_brush,
            );

            // Crisp mode-colored selection outline (Blue=Capture, Red=Video, Indigo=Scroll, Green=OCR)
            let (ar, ag, ab) = state.mode.accent_rgb();
            state.gfx.accent_brush.SetColor(&D2D1_COLOR_F {
                r: ar,
                g: ag,
                b: ab,
                a: 1.0,
            });
            rt.DrawRectangle(
                &D2D_RECT_F {
                    left: l + 1.0,
                    top: t + 1.0,
                    right: (r - 1.0).max(l + 1.0),
                    bottom: (b - 1.0).max(t + 1.0),
                },
                &state.gfx.accent_brush,
                2.5,
                None,
            );

            // Dimension + mode badge above (or inside top-left of) selection
            let s = state.ui_scale;
            let badge_w = 164.0 * s;
            let badge_h = 26.0 * s;
            let badge_x = l.min((w - badge_w).max(0.0));
            let badge_y = if t >= badge_h + 6.0 * s {
                t - badge_h - 6.0 * s
            } else {
                t + 6.0 * s
            };
            let badge_rect = D2D_RECT_F {
                left: badge_x,
                top: badge_y,
                right: badge_x + badge_w,
                bottom: badge_y + badge_h,
            };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: badge_rect,
                    radiusX: 6.0 * s,
                    radiusY: 6.0 * s,
                },
                &state.gfx.dark_hud_brush,
            );
            let dim_label = format!("{} • {} × {}", state.mode.tag(), sel.width, sel.height);
            draw_hud_text(
                rt,
                &state.gfx.text_format,
                &state.gfx.white_brush,
                &dim_label,
                D2D_RECT_F {
                    left: badge_x + 8.0 * s,
                    top: badge_y + 4.0 * s,
                    right: badge_x + badge_w - 4.0 * s,
                    bottom: badge_y + badge_h,
                },
            );
        } else {
            rt.FillRectangle(&full_rect, &state.gfx.dim_brush);
        }

        // 3. Unified PrintScreen Floating Mode Pill Bar (hidden while actively dragging a region)
        if !state.is_dragging {
            draw_unified_top_bar(state);
        }

        // 4. Pixel Magnifier Loupe (hidden while hovering over the top mode bar)
        let (in_bar, _) = hit_top_bar(state, state.cursor_local);
        if !in_bar {
            draw_magnifier_loupe(state, w, h);
        }

        let _ = rt.EndDraw(None, None);
    }
}

unsafe fn draw_unified_top_bar(state: &OverlayState<'_>) {
    let rt = &state.gfx.render_target;
    let s = state.ui_scale;
    let (bar_rect, pills) = top_bar_layout(state);
    let bar_rr = D2D1_ROUNDED_RECT {
        rect: bar_rect,
        radiusX: 13.0 * s,
        radiusY: 13.0 * s,
    };

    unsafe {
        // Light-Mode crisp capsule with soft shadow halo
        rt.FillRoundedRectangle(&bar_rr, &state.gfx.bar_bg_brush);
        rt.DrawRoundedRectangle(&bar_rr, &state.gfx.bar_border_brush, 1.5 * s, None);

        // Divider between the 4 region modes and the 2 instant action buttons
        if let (Some((r3, _, _)), Some((r4, _, _))) = (pills.get(3), pills.get(4)) {
            let div_x = (r3.right + r4.left) * 0.5;
            rt.DrawLine(
                D2D_POINT_2F {
                    x: div_x,
                    y: bar_rect.top + 10.0 * s,
                },
                D2D_POINT_2F {
                    x: div_x,
                    y: bar_rect.bottom - 10.0 * s,
                },
                &state.gfx.bar_border_brush,
                1.5 * s,
                None,
            );
        }

        for (rect, hit, label) in pills {
            let is_active = hit == TopPillHit::Mode(state.mode);
            let is_hovered = state.hovered_pill == Some(hit);
            let rr = D2D1_ROUNDED_RECT {
                rect,
                radiusX: 8.0 * s,
                radiusY: 8.0 * s,
            };

            if is_active {
                let (ar, ag, ab) = state.mode.accent_rgb();
                state.gfx.accent_brush.SetColor(&D2D1_COLOR_F {
                    r: ar,
                    g: ag,
                    b: ab,
                    a: 1.0,
                });
                rt.FillRoundedRectangle(&rr, &state.gfx.accent_brush);
            } else if is_hovered {
                rt.FillRoundedRectangle(&rr, &state.gfx.pill_hover_brush);
            }

            let txt_brush = if is_active {
                &state.gfx.white_brush
            } else {
                &state.gfx.pill_text_brush
            };
            draw_hud_text(
                rt,
                &state.gfx.pill_font,
                txt_brush,
                label,
                D2D_RECT_F {
                    left: rect.left,
                    top: rect.top + 8.0 * s,
                    right: rect.right,
                    bottom: rect.bottom,
                },
            );
        }
    }
}

unsafe fn draw_magnifier_loupe(state: &OverlayState<'_>, screen_w: f32, screen_h: f32) {
    let rt = &state.gfx.render_target;
    const GRID: i32 = 11;
    const HALF: i32 = GRID / 2;
    const ZOOM: f32 = 12.0;
    const LOUPE_SIZE: f32 = (GRID as f32) * ZOOM; // 132px
    const INFO_H: f32 = 46.0;
    const TOTAL_W: f32 = LOUPE_SIZE;
    const TOTAL_H: f32 = LOUPE_SIZE + INFO_H;

    let cx = state.cursor_local.x as f32;
    let cy = state.cursor_local.y as f32;

    // Position loupe offset from cursor, flipping automatically near right/bottom edges
    let mut lx = cx + 22.0;
    let mut ly = cy + 22.0;
    if lx + TOTAL_W + 8.0 > screen_w {
        lx = (cx - TOTAL_W - 22.0).max(8.0);
    }
    if ly + TOTAL_H + 8.0 > screen_h {
        ly = (cy - TOTAL_H - 22.0).max(8.0);
    }

    let src_left = (state.cursor_local.x - HALF)
        .clamp(0, (state.desktop.image.width() as i32 - GRID).max(0)) as f32;
    let src_top = (state.cursor_local.y - HALF)
        .clamp(0, (state.desktop.image.height() as i32 - GRID).max(0)) as f32;
    let src_rect = D2D_RECT_F {
        left: src_left,
        top: src_top,
        right: (src_left + GRID as f32).min(screen_w),
        bottom: (src_top + GRID as f32).min(screen_h),
    };
    let dst_rect = D2D_RECT_F {
        left: lx,
        top: ly,
        right: lx + LOUPE_SIZE,
        bottom: ly + LOUPE_SIZE,
    };

    // SAFETY: Draws zoomed nearest-neighbor pixel grid and HUD text inside active D2D frame.
    unsafe {
        rt.DrawBitmap(
            &state.gfx.desktop_bitmap,
            Some(&dst_rect),
            1.0,
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            Some(&src_rect),
        );

        // Center pixel crosshair & highlight box
        let mid_x = lx + (HALF as f32) * ZOOM;
        let mid_y = ly + (HALF as f32) * ZOOM;
        rt.DrawLine(
            D2D_POINT_2F {
                x: lx,
                y: mid_y + ZOOM * 0.5,
            },
            D2D_POINT_2F {
                x: lx + LOUPE_SIZE,
                y: mid_y + ZOOM * 0.5,
            },
            &state.gfx.cyan_brush,
            1.0,
            None,
        );
        rt.DrawLine(
            D2D_POINT_2F {
                x: mid_x + ZOOM * 0.5,
                y: ly,
            },
            D2D_POINT_2F {
                x: mid_x + ZOOM * 0.5,
                y: ly + LOUPE_SIZE,
            },
            &state.gfx.cyan_brush,
            1.0,
            None,
        );
        rt.DrawRectangle(
            &D2D_RECT_F {
                left: mid_x,
                top: mid_y,
                right: mid_x + ZOOM,
                bottom: mid_y + ZOOM,
            },
            &state.gfx.white_brush,
            1.5,
            None,
        );

        // Outer border around loupe + info footer
        let info_rect = D2D_RECT_F {
            left: lx,
            top: ly + LOUPE_SIZE,
            right: lx + TOTAL_W,
            bottom: ly + TOTAL_H,
        };
        rt.FillRectangle(&info_rect, &state.gfx.dark_hud_brush);
        rt.DrawRectangle(
            &D2D_RECT_F {
                left: lx,
                top: ly,
                right: lx + TOTAL_W,
                bottom: ly + TOTAL_H,
            },
            &state.gfx.cyan_brush,
            1.5,
            None,
        );

        // Color swatch + HEX + hint
        let color = sample_cursor_color(state);
        state.gfx.swatch_brush.SetColor(&D2D1_COLOR_F {
            r: f32::from(color.r) / 255.0,
            g: f32::from(color.g) / 255.0,
            b: f32::from(color.b) / 255.0,
            a: 1.0,
        });
        let swatch_rect = D2D_RECT_F {
            left: lx + 8.0,
            top: ly + LOUPE_SIZE + 7.0,
            right: lx + 20.0,
            bottom: ly + LOUPE_SIZE + 19.0,
        };
        rt.FillRectangle(&swatch_rect, &state.gfx.swatch_brush);
        rt.DrawRectangle(&swatch_rect, &state.gfx.white_brush, 1.0, None);

        let hex_line = format!("{} [C]", color.to_hex_rgb());
        draw_hud_text(
            rt,
            &state.gfx.text_format,
            &state.gfx.white_brush,
            &hex_line,
            D2D_RECT_F {
                left: lx + 26.0,
                top: ly + LOUPE_SIZE + 5.0,
                right: lx + TOTAL_W - 4.0,
                bottom: ly + LOUPE_SIZE + 24.0,
            },
        );

        let coord_line = format!(
            "({},{}) Esc",
            state.cursor_local.x + state.desktop.bounds.x,
            state.cursor_local.y + state.desktop.bounds.y
        );
        draw_hud_text(
            rt,
            &state.gfx.text_format,
            &state.gfx.cyan_brush,
            &coord_line,
            D2D_RECT_F {
                left: lx + 8.0,
                top: ly + LOUPE_SIZE + 24.0,
                right: lx + TOTAL_W - 4.0,
                bottom: ly + TOTAL_H - 2.0,
            },
        );
    }
}

unsafe fn draw_hud_text(
    rt: &ID2D1HwndRenderTarget,
    format: &IDWriteTextFormat,
    brush: &ID2D1SolidColorBrush,
    text: &str,
    rect: D2D_RECT_F,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: Renders UTF-16 slice using valid DirectWrite text format inside active D2D frame.
    unsafe {
        rt.DrawText(
            &wide,
            format,
            &rect,
            brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

fn lparam_to_point(lparam: LPARAM) -> Point {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    Point { x, y }
}

fn is_key_down(vk: i32) -> bool {
    // SAFETY: Queries asynchronous high-bit key state for Shift/Ctrl modifiers.
    unsafe { (GetKeyState(vk) as u16 & 0x8000) != 0 }
}

struct SlotGuard;
impl Drop for SlotGuard {
    fn drop(&mut self) {
        OVERLAY_PTR.with(|slot| *slot.borrow_mut() = None);
    }
}

struct WindowGuard(HWND);
impl Drop for WindowGuard {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            // SAFETY: Ensures overlay window is torn down on early exit.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
}

struct ClassGuard {
    class_wide: Vec<u16>,
    hinstance: HINSTANCE,
}
impl Drop for ClassGuard {
    fn drop(&mut self) {
        // SAFETY: Unregisters temporary overlay window class after window destruction.
        let _ = unsafe { UnregisterClassW(PCWSTR(self.class_wide.as_ptr()), self.hinstance) };
    }
}
