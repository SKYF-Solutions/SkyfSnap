//! Native Windows Direct2D + DirectWrite Preview & Vector Annotation Editor (`Win32PreviewEditor`).
//!
//! Opens immediately after capture (< 25ms) so users can inspect, draw freehand pen, highlight
//! (translucent yellow/green/red/blue), draw arrows/boxes, type Unicode/Vietnamese subtitles,
//! stamp auto-incrementing `1-2-3` badges, pixelate/blur sensitive areas, or spotlight regions.
//! Every edit automatically re-renders via WIC+Direct2D and syncs to the Clipboard for instant
//! `Ctrl+V` sharing into Zalo, Discord, Slack, and Telegram.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::{
    CopyRenderedCallback, EditorHooks, PreviewEditorPort, SaveRenderedCallback,
};
use skyfsnap_application::ports::system::MemoryTrimmerPort;
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::annotation::{AnnotationCanvas, AnnotationShape, ToolKind, PALETTE_COLORS};
use skyfsnap_domain::beautifier::{BackgroundPreset, BeautifierConfig};
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::geometry::{Point, Rect};
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::settings::AppTheme;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapCacheOnLoad, WICBitmapLockRead, WICRect,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, ShowWindow,
    SystemParametersInfoW, TranslateMessage, UnregisterClassW, CS_HREDRAW, CS_VREDRAW, IDC_ARROW,
    IDC_CROSS, MSG, SPI_GETWORKAREA, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CHAR,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SIZE, WNDCLASSW, WS_CAPTION,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_SYSMENU, WS_THICKFRAME,
};

use crate::configure_window_theme_and_dpi;
use crate::encode_wide;
use crate::load_app_icon;
use crate::memory::Win32MemoryTrimmer;

const TOOLBAR_ROW1_H: f32 = 44.0;
const TOOLBAR_H: f32 = 88.0;
const STATUSBAR_H: f32 = 30.0;
const CANVAS_PAD: f32 = 14.0;

static ACTIVE_EDITOR_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Default)]
pub struct Win32PreviewEditor;

impl Win32PreviewEditor {
    pub fn new() -> Self {
        Self
    }
}

impl PreviewEditorPort for Win32PreviewEditor {
    fn open_preview_editor(
        &self,
        base_image: PixelBuffer,
        beautifier: BeautifierConfig,
        theme: AppTheme,
        copied_initial: bool,
        saved_path: Option<PathBuf>,
        on_copy_rendered: CopyRenderedCallback,
        on_save_rendered: SaveRenderedCallback,
        hooks: EditorHooks,
    ) {
        // Close any previous preview editor window cleanly so captures never pile up.
        let prev = ACTIVE_EDITOR_HWND.swap(0, Ordering::SeqCst);
        if prev != 0 {
            let _ = unsafe { PostMessageW(HWND(prev as *mut _), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }

        let _ = std::thread::Builder::new()
            .name("skyfsnap-editor".to_string())
            .spawn(move || {
                let _ = run_editor_window(
                    base_image,
                    beautifier,
                    theme,
                    copied_initial,
                    saved_path,
                    on_copy_rendered,
                    on_save_rendered,
                    hooks,
                );
                Win32MemoryTrimmer::new().trim_working_set();
            });
    }
}

const TOOLBAR_TOOLS: [ToolKind; 8] = [
    ToolKind::Freehand,
    ToolKind::Highlighter,
    ToolKind::Arrow,
    ToolKind::Rectangle,
    ToolKind::Text,
    ToolKind::StepBadge,
    ToolKind::Blur,
    ToolKind::Spotlight,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolbarHit {
    NewCapture,
    SwitchRecordVideo,
    SwitchScrollCapture,
    SwitchOcr,
    Tool(ToolKind),
    Color(usize),
    SizeSlider,
    ToggleBg,
    BgPreset(usize),
    SmartRedact,
    ScanQr,
    Pin,
    Undo,
    Redo,
    Copy,
    Save,
    Settings,
}

const MIN_STROKE: f32 = 1.0;
const MAX_STROKE: f32 = 24.0;

fn stroke_from_slider_x(slider_rect: D2D_RECT_F, cx: f32) -> f32 {
    let track_l = slider_rect.left + 8.0;
    let track_r = (slider_rect.right - 36.0).max(track_l + 10.0);
    let t = ((cx - track_l) / (track_r - track_l)).clamp(0.0, 1.0);
    (MIN_STROKE + t * (MAX_STROKE - MIN_STROKE)).round()
}

fn slider_thumb_x(slider_rect: D2D_RECT_F, stroke: f32) -> f32 {
    let track_l = slider_rect.left + 8.0;
    let track_r = (slider_rect.right - 36.0).max(track_l + 10.0);
    let t = ((stroke - MIN_STROKE) / (MAX_STROKE - MIN_STROKE)).clamp(0.0, 1.0);
    track_l + t * (track_r - track_l)
}

fn effective_highlight_width(stroke: f32) -> f32 {
    (stroke * 4.5).clamp(8.0, 64.0)
}

fn effective_badge_radius(stroke: f32) -> f32 {
    (stroke * 1.4 + 10.0).clamp(11.0, 34.0)
}

fn effective_blur_block(stroke: f32) -> u32 {
    (stroke * 1.4 + 6.0).round().clamp(6.0, 40.0) as u32
}

struct ActiveTextInput {
    position: Point,
    text: String,
    color: ColorRgba,
}

struct ImageViewport {
    /// Outer Showcase gradient backdrop rect (equals `dst` when beautifier is disabled).
    backdrop: D2D_RECT_F,
    /// Inner screenshot card rect where coordinates map 1:1 to `base_image`.
    dst: D2D_RECT_F,
    scale: f32,
}

struct EditorGfx {
    d2d_factory: ID2D1Factory,
    rt: ID2D1HwndRenderTarget,
    /// Bitmap holding the base image (with any `Blur` mosaic regions pre-applied).
    display_bitmap: ID2D1Bitmap,
    round_stroke: ID2D1StrokeStyle,
    font_ui: IDWriteTextFormat,
    font_btn: IDWriteTextFormat,
    font_subtitle: IDWriteTextFormat,
    font_badge: IDWriteTextFormat,
}

struct EditorState {
    base_image: PixelBuffer,
    beautifier: BeautifierConfig,
    theme: AppTheme,
    canvas: AnnotationCanvas,
    active_tool: ToolKind,
    active_color_idx: usize,
    stroke_width: f32,
    dragging_slider: bool,
    dragging: bool,
    drag_origin: Point,
    draft_shape: Option<AnnotationShape>,
    active_text: Option<ActiveTextInput>,
    status_message: String,
    dpi_scale: f32,
    client_w: f32,
    client_h: f32,
    on_copy: CopyRenderedCallback,
    on_save: SaveRenderedCallback,
    hooks: EditorHooks,
    gfx: EditorGfx,
}

thread_local! {
    static EDITOR_PTR: RefCell<Option<*mut EditorState>> = const { RefCell::new(None) };
}

#[allow(clippy::too_many_arguments)]
fn run_editor_window(
    base_image: PixelBuffer,
    beautifier: BeautifierConfig,
    theme: AppTheme,
    copied_initial: bool,
    saved_path: Option<PathBuf>,
    on_copy: CopyRenderedCallback,
    on_save: SaveRenderedCallback,
    hooks: EditorHooks,
) -> AppResult<()> {
    // SAFETY: Initializes COM STA on editor thread for WIC offscreen bitmap export.
    let com_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _com_guard = com_hr.is_ok().then_some(ComGuard);

    let class_name = format!(
        "skyfSnap_EditorD2D_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let class_wide = encode_wide(&class_name);
    let title_wide = encode_wide("SkyfSnap — Preview & Edit");

    let hmodule = unsafe { GetModuleHandleW(None) }
        .map_err(|e| ApplicationError::Overlay(format!("GetModuleHandleW: {e}")))?;
    let hinstance = HINSTANCE(hmodule.0);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(editor_wnd_proc),
        hInstance: hinstance,
        hIcon: load_app_icon(hinstance, 0),
        hCursor: cursor,
        lpszClassName: PCWSTR(class_wide.as_ptr()),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(ApplicationError::Overlay(
            "RegisterClassW for editor failed".to_string(),
        ));
    }
    let _class_guard = ClassGuard {
        class_wide: class_wide.clone(),
        hinstance,
    };

    // Size window tightly around the screenshot + showcase backdrop so there's no wasted empty border.
    let mut work = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let work_w = (work.right - work.left).max(900);
    let work_h = (work.bottom - work.top).max(600);
    let max_w = (work_w as f32 * 0.84) as i32;
    let max_h = (work_h as f32 * 0.84) as i32;

    let (pad_x, pad_y) = if beautifier.enabled {
        beautifier.resolved_padding(base_image.width(), base_image.height())
    } else {
        (0, 0)
    };
    let content_w = (base_image.width() + pad_x * 2) as i32;
    let content_h = (base_image.height() + pad_y * 2) as i32;

    let desired_w = (content_w + 48).clamp(860, max_w);
    let desired_h = (content_h + (TOOLBAR_H + STATUSBAR_H) as i32 + 76).clamp(500, max_h);
    let win_x = work.left + (work_w - desired_w) / 2;
    let win_y = work.top + (work_h - desired_h) / 2;

    let style = WS_OVERLAPPEDWINDOW
        | WS_CAPTION
        | WS_SYSMENU
        | WS_THICKFRAME
        | WS_MINIMIZEBOX
        | WS_MAXIMIZEBOX;
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(class_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            style,
            win_x,
            win_y,
            desired_w,
            desired_h,
            None,
            None,
            hinstance,
            None,
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateWindowExW editor: {e}")))?;

    ACTIVE_EDITOR_HWND.store(hwnd.0 as isize, Ordering::SeqCst);

    // Apply Light/Dark title bar & monitor DPI, then fit window tightly around the scaled content.
    let dpi = configure_window_theme_and_dpi(hwnd, theme == AppTheme::Dark);
    let dpi_scale = dpi / 96.0;
    let min_phys_w = ((960.0 * dpi_scale) as i32).min(max_w);
    let min_phys_h = ((540.0 * dpi_scale) as i32).min(max_h);
    let chrome_w = (44.0 * dpi_scale) as i32;
    let chrome_h = ((TOOLBAR_H + STATUSBAR_H + CANVAS_PAD * 2.0 + 44.0) * dpi_scale) as i32;
    // Fit physical window neatly to content dimensions (clamped to screen work area)
    let fit_w = (content_w + chrome_w).clamp(min_phys_w, max_w);
    let fit_h = (content_h + chrome_h).clamp(min_phys_h, max_h);
    let nx = work.left + (work_w - fit_w) / 2;
    let ny = work.top + (work_h - fit_h) / 2;
    let _ = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            nx,
            ny,
            fit_w,
            fit_h,
            windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
        )
    };

    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let cw = (client.right - client.left).max(1) as u32;
    let ch = (client.bottom - client.top).max(1) as u32;

    let gfx = create_editor_gfx(hwnd, cw, ch, dpi, &base_image)?;

    let status_message = if let Some(ref p) = saved_path {
        format!(
            "Saved & Copied ({})  •  {}×{}  •  Vẽ hoặc gõ chữ, tự động Copy để Ctrl+V",
            p.file_name().and_then(|s| s.to_str()).unwrap_or("file"),
            base_image.width(),
            base_image.height()
        )
    } else if copied_initial {
        format!(
            "Copied ✓  •  {}×{}  •  Chọn công cụ phía trên để vẽ / Highlight / gõ phụ đề (tự động Copy)",
            base_image.width(),
            base_image.height()
        )
    } else {
        format!(
            "{}×{}  •  Ctrl+C: Copy  |  Ctrl+S: Save  |  Esc: Close",
            base_image.width(),
            base_image.height()
        )
    };

    let mut state = EditorState {
        base_image,
        beautifier,
        theme,
        canvas: AnnotationCanvas::new(),
        active_tool: ToolKind::Highlighter, // Start with Highlighter ready (user's favorite!)
        active_color_idx: 1,                // Yellow highlight by default
        stroke_width: 4.0,                  // Paint-style slider (1px..24px)
        dragging_slider: false,
        dragging: false,
        drag_origin: Point::default(),
        draft_shape: None,
        active_text: None,
        status_message,
        dpi_scale,
        client_w: cw as f32 / dpi_scale,
        client_h: ch as f32 / dpi_scale,
        on_copy,
        on_save,
        hooks,
        gfx,
    };

    EDITOR_PTR.with(|slot| *slot.borrow_mut() = Some(&mut state as *mut EditorState));
    let _slot_guard = SlotGuard;

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let _ =
        ACTIVE_EDITOR_HWND.compare_exchange(hwnd.0 as isize, 0, Ordering::SeqCst, Ordering::SeqCst);
    Ok(())
}

fn create_editor_gfx(
    hwnd: HWND,
    client_w: u32,
    client_h: u32,
    dpi: f32,
    base_image: &PixelBuffer,
) -> AppResult<EditorGfx> {
    let err = |msg: String| ApplicationError::Overlay(msg);
    let d2d_factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| err(format!("D2D1CreateFactory: {e}")))?;

    let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
        dpiX: dpi,
        dpiY: dpi,
        ..Default::default()
    };
    let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U {
            width: client_w,
            height: client_h,
        },
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };
    let rt = unsafe { d2d_factory.CreateHwndRenderTarget(&rt_props, &hwnd_props) }
        .map_err(|e| err(format!("CreateHwndRenderTarget: {e}")))?;

    let display_bitmap = upload_pixel_buffer_to_d2d(&rt, base_image)?;

    let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        ..Default::default()
    };
    let round_stroke = unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None) }
        .map_err(|e| err(format!("CreateStrokeStyle: {e}")))?;

    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|e| err(format!("DWriteCreateFactory: {e}")))?;

    let font_ui = make_font(&dwrite, 12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;
    let font_btn = make_font(&dwrite, 13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, true)?;
    let font_subtitle = make_font(&dwrite, 20.0, DWRITE_FONT_WEIGHT_BOLD, false)?;
    let font_badge = make_font(&dwrite, 14.0, DWRITE_FONT_WEIGHT_BOLD, true)?;

    Ok(EditorGfx {
        d2d_factory,
        rt,
        display_bitmap,
        round_stroke,
        font_ui,
        font_btn,
        font_subtitle,
        font_badge,
    })
}

fn make_font(
    dwrite: &IDWriteFactory,
    size: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    centered: bool,
) -> AppResult<IDWriteTextFormat> {
    let fmt = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("vi-vn"),
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateTextFormat: {e}")))?;
    if centered {
        let _ = unsafe { fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER) };
    }
    Ok(fmt)
}

fn upload_pixel_buffer_to_d2d(
    rt: &ID2D1RenderTarget,
    image: &PixelBuffer,
) -> AppResult<ID2D1Bitmap> {
    let bmp_props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    unsafe {
        rt.CreateBitmap(
            D2D_SIZE_U {
                width: image.width(),
                height: image.height(),
            },
            Some(image.bgra_bytes().as_ptr().cast()),
            image.stride(),
            &bmp_props,
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateBitmap: {e}")))
}

fn compute_viewport(state: &EditorState) -> ImageViewport {
    let avail_w = (state.client_w - CANVAS_PAD * 2.0).max(1.0);
    let avail_h = (state.client_h - TOOLBAR_H - STATUSBAR_H - CANVAS_PAD * 2.0).max(1.0);
    let img_w = state.base_image.width().max(1) as f32;
    let img_h = state.base_image.height().max(1) as f32;
    let (pad_x_px, pad_y_px) = if state.beautifier.enabled {
        let (px, py) = state
            .beautifier
            .resolved_padding(state.base_image.width(), state.base_image.height());
        (px as f32, py as f32)
    } else {
        (0.0, 0.0)
    };
    let total_w = img_w + pad_x_px * 2.0;
    let total_h = img_h + pad_y_px * 2.0;
    // Scale to fill viewport cleanly (allow mild upscale on HiDPI so image fills the preview nicely).
    let scale = (avail_w / total_w).min(avail_h / total_h).min(1.5);
    let outer_w = total_w * scale;
    let outer_h = total_h * scale;
    let outer_left = (state.client_w - outer_w) * 0.5;
    let outer_top = TOOLBAR_H + CANVAS_PAD + (avail_h - outer_h) * 0.5;
    let pad_x_dip = pad_x_px * scale;
    let pad_y_dip = pad_y_px * scale;
    let backdrop = D2D_RECT_F {
        left: outer_left,
        top: outer_top,
        right: outer_left + outer_w,
        bottom: outer_top + outer_h,
    };
    let dst = D2D_RECT_F {
        left: outer_left + pad_x_dip,
        top: outer_top + pad_y_dip,
        right: outer_left + outer_w - pad_x_dip,
        bottom: outer_top + outer_h - pad_y_dip,
    };
    ImageViewport {
        backdrop,
        dst,
        scale,
    }
}

fn client_to_image_point(
    vp: &ImageViewport,
    cx: f32,
    cy: f32,
    img_w: u32,
    img_h: u32,
) -> Option<Point> {
    if cx < vp.dst.left || cx > vp.dst.right || cy < vp.dst.top || cy > vp.dst.bottom {
        return None;
    }
    let ix = ((cx - vp.dst.left) / vp.scale).round() as i32;
    let iy = ((cy - vp.dst.top) / vp.scale).round() as i32;
    Some(Point {
        x: ix.clamp(0, img_w.saturating_sub(1) as i32),
        y: iy.clamp(0, img_h.saturating_sub(1) as i32),
    })
}

fn client_to_image_point_clamped(
    vp: &ImageViewport,
    cx: f32,
    cy: f32,
    img_w: u32,
    img_h: u32,
) -> Point {
    let ix = ((cx - vp.dst.left) / vp.scale).round() as i32;
    let iy = ((cy - vp.dst.top) / vp.scale).round() as i32;
    Point {
        x: ix.clamp(0, img_w.saturating_sub(1) as i32),
        y: iy.clamp(0, img_h.saturating_sub(1) as i32),
    }
}

fn toolbar_layout(client_w: f32) -> Vec<(D2D_RECT_F, ToolbarHit)> {
    let mut items = Vec::with_capacity(38);

    // ── Row 1 (y: 6..38): Mode / Capture / Power Actions (left) + Undo / Redo / Copy / Save / Cài đặt (right)
    let r1_y0 = 6.0;
    let r1_y1 = 38.0;
    let mut x1 = 12.0;

    for (hit, w) in [
        (ToolbarHit::NewCapture, 80.0),
        (ToolbarHit::SwitchRecordVideo, 92.0),
        (ToolbarHit::SwitchScrollCapture, 82.0),
        (ToolbarHit::SwitchOcr, 44.0),
        (ToolbarHit::Pin, 70.0),
        (ToolbarHit::SmartRedact, 60.0),
        (ToolbarHit::ScanQr, 62.0),
    ] {
        items.push((
            D2D_RECT_F {
                left: x1,
                top: r1_y0,
                right: x1 + w,
                bottom: r1_y1,
            },
            hit,
        ));
        x1 += w + 5.0;
    }

    let settings_r = D2D_RECT_F {
        left: (client_w - 76.0).max(x1 + 228.0),
        top: r1_y0,
        right: (client_w - 12.0).max(x1 + 292.0),
        bottom: r1_y1,
    };
    let save_r = D2D_RECT_F {
        left: settings_r.left - 58.0,
        top: r1_y0,
        right: settings_r.left - 5.0,
        bottom: r1_y1,
    };
    let copy_r = D2D_RECT_F {
        left: save_r.left - 58.0,
        top: r1_y0,
        right: save_r.left - 5.0,
        bottom: r1_y1,
    };
    let redo_r = D2D_RECT_F {
        left: copy_r.left - 54.0,
        top: r1_y0,
        right: copy_r.left - 6.0,
        bottom: r1_y1,
    };
    let undo_r = D2D_RECT_F {
        left: redo_r.left - 52.0,
        top: r1_y0,
        right: redo_r.left - 4.0,
        bottom: r1_y1,
    };

    items.push((undo_r, ToolbarHit::Undo));
    items.push((redo_r, ToolbarHit::Redo));
    items.push((copy_r, ToolbarHit::Copy));
    items.push((save_r, ToolbarHit::Save));
    items.push((settings_r, ToolbarHit::Settings));

    // ── Row 2 (y: 50..82): 8 Markup Tools + 6 Drawing Colors + S/M/L/XL Line Size + BG & 6 BG Color Swatches
    let r2_y0 = 50.0;
    let r2_y1 = 82.0;
    let mut x2 = 12.0;

    for tool in TOOLBAR_TOOLS {
        let w = match tool {
            ToolKind::Highlighter => 68.0,
            ToolKind::Arrow | ToolKind::StepBadge => 50.0,
            _ => 44.0,
        };
        items.push((
            D2D_RECT_F {
                left: x2,
                top: r2_y0,
                right: x2 + w,
                bottom: r2_y1,
            },
            ToolbarHit::Tool(tool),
        ));
        x2 += w + 4.0;
    }

    // 6 Drawing Color Circles
    x2 += 6.0;
    for idx in 0..PALETTE_COLORS.len() {
        items.push((
            D2D_RECT_F {
                left: x2,
                top: 54.0,
                right: x2 + 22.0,
                bottom: 78.0,
            },
            ToolbarHit::Color(idx),
        ));
        x2 += 24.0;
    }

    // Paint-style Border / Line Width Slider (1px..24px)
    x2 += 8.0;
    items.push((
        D2D_RECT_F {
            left: x2,
            top: r2_y0,
            right: x2 + 124.0,
            bottom: r2_y1,
        },
        ToolbarHit::SizeSlider,
    ));
    x2 += 128.0;

    // Showcase BG Toggle + 6 Direct Background Color Swatch Squares
    x2 += 8.0;
    items.push((
        D2D_RECT_F {
            left: x2,
            top: r2_y0,
            right: x2 + 36.0,
            bottom: r2_y1,
        },
        ToolbarHit::ToggleBg,
    ));
    x2 += 41.0;

    for idx in 0..BackgroundPreset::ALL.len() {
        items.push((
            D2D_RECT_F {
                left: x2,
                top: 54.0,
                right: x2 + 24.0,
                bottom: 78.0,
            },
            ToolbarHit::BgPreset(idx),
        ));
        x2 += 27.0;
    }

    items
}

fn hit_toolbar(client_w: f32, x: f32, y: f32) -> Option<ToolbarHit> {
    if y > TOOLBAR_H {
        return None;
    }
    toolbar_layout(client_w)
        .into_iter()
        .find(|(r, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
        .map(|(_, hit)| hit)
}

fn active_color(state: &EditorState) -> ColorRgba {
    PALETTE_COLORS
        .get(state.active_color_idx)
        .copied()
        .unwrap_or(PALETTE_COLORS[0])
}

/// Apply all `AnnotationShape::Blur` regions to a copy of `base_image` so both live Direct2D
/// preview and offscreen WIC export display crisp pixelation without extra shaders.
fn build_blurred_base(
    base: &PixelBuffer,
    canvas: &AnnotationCanvas,
    draft: Option<&AnnotationShape>,
) -> PixelBuffer {
    let mut blur_rects: Vec<(Rect, u32)> = canvas
        .shapes()
        .iter()
        .filter_map(|s| match s {
            AnnotationShape::Blur { rect, block_size } => Some((*rect, *block_size)),
            _ => None,
        })
        .collect();
    if let Some(AnnotationShape::Blur { rect, block_size }) = draft {
        blur_rects.push((*rect, *block_size));
    }
    if blur_rects.is_empty() {
        return base.clone();
    }

    let w = base.width();
    let h = base.height();
    let stride = w * 4;
    let mut bgra = vec![0u8; (stride as usize) * (h as usize)];
    for y in 0..h as usize {
        let src_start = y * (base.stride() as usize);
        let dst_start = y * (stride as usize);
        bgra[dst_start..dst_start + stride as usize]
            .copy_from_slice(&base.bgra_bytes()[src_start..src_start + stride as usize]);
    }

    for (rect, block) in blur_rects {
        let step = block.max(6) as i32;
        let x0 = rect.x.max(0);
        let y0 = rect.y.max(0);
        let x1 = rect.right().min(w as i32);
        let y1 = rect.bottom().min(h as i32);
        let mut by = y0;
        while by < y1 {
            let mut bx = x0;
            while bx < x1 {
                let ex = (bx + step).min(x1);
                let ey = (by + step).min(y1);
                let (mut sb, mut sg, mut sr, mut cnt) = (0u64, 0u64, 0u64, 0u64);
                for y in by..ey {
                    for x in bx..ex {
                        let idx = (y as usize) * (stride as usize) + (x as usize) * 4;
                        sb += u64::from(bgra[idx]);
                        sg += u64::from(bgra[idx + 1]);
                        sr += u64::from(bgra[idx + 2]);
                        cnt += 1;
                    }
                }
                if let (Some(ab), Some(ag), Some(ar)) = (
                    sb.checked_div(cnt),
                    sg.checked_div(cnt),
                    sr.checked_div(cnt),
                ) {
                    let (ab, ag, ar) = (ab as u8, ag as u8, ar as u8);
                    for y in by..ey {
                        for x in bx..ex {
                            let idx = (y as usize) * (stride as usize) + (x as usize) * 4;
                            bgra[idx] = ab;
                            bgra[idx + 1] = ag;
                            bgra[idx + 2] = ar;
                            bgra[idx + 3] = 255;
                        }
                    }
                }
                bx += step;
            }
            by += step;
        }
    }

    PixelBuffer::from_bgra(w, h, stride, bgra).unwrap_or_else(|_| base.clone())
}

fn refresh_display_bitmap(state: &mut EditorState) {
    let composed = build_blurred_base(&state.base_image, &state.canvas, state.draft_shape.as_ref());
    if let Ok(bmp) = upload_pixel_buffer_to_d2d(&state.gfx.rt, &composed) {
        state.gfx.display_bitmap = bmp;
    }
}

/// Flatten `base_image` + all vector annotations (including Unicode/Vietnamese DirectWrite text)
/// at exact 1:1 native image resolution via a WIC Offscreen Direct2D Render Target (< 5ms).
fn render_final_to_pixel_buffer(state: &EditorState) -> AppResult<PixelBuffer> {
    let blurred_base = build_blurred_base(&state.base_image, &state.canvas, None);
    if state.canvas.is_empty() {
        return Ok(blurred_base);
    }

    let err = |msg: String| ApplicationError::Encoding(msg);
    let w = blurred_base.width();
    let h = blurred_base.height();

    // SAFETY: Creates in-memory WIC bitmap & Direct2D render target for exact 1:1 export.
    let wic: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| err(format!("CoCreateInstance(WIC): {e}")))?;

    let wic_bmp =
        unsafe { wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad) }
            .map_err(|e| err(format!("WIC CreateBitmap: {e}")))?;

    let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
        dpiX: 96.0,
        dpiY: 96.0,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        ..Default::default()
    };
    let rt: ID2D1RenderTarget = unsafe {
        state
            .gfx
            .d2d_factory
            .CreateWicBitmapRenderTarget(&wic_bmp, &rt_props)
    }
    .map_err(|e| err(format!("CreateWicBitmapRenderTarget: {e}")))?;

    let d2d_base = upload_pixel_buffer_to_d2d(&rt, &blurred_base)?;
    let full_vp = ImageViewport {
        backdrop: D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: w as f32,
            bottom: h as f32,
        },
        dst: D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: w as f32,
            bottom: h as f32,
        },
        scale: 1.0,
    };

    unsafe {
        rt.BeginDraw();
        rt.DrawBitmap(
            &d2d_base,
            Some(&full_vp.dst),
            1.0,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            None,
        );
        draw_all_shapes_d2d(
            &rt,
            &state.gfx.round_stroke,
            &state.gfx.font_subtitle,
            &state.gfx.font_badge,
            &full_vp,
            state.canvas.shapes(),
            None,
            None,
        );
        rt.EndDraw(None, None)
            .map_err(|e| err(format!("Offscreen EndDraw: {e}")))?;
    }

    let lock_rect = WICRect {
        X: 0,
        Y: 0,
        Width: w as i32,
        Height: h as i32,
    };
    let lock = unsafe { wic_bmp.Lock(&lock_rect, WICBitmapLockRead.0 as u32) }
        .map_err(|e| err(format!("WIC Lock: {e}")))?;

    let stride = unsafe { lock.GetStride() }.map_err(|e| err(format!("GetStride: {e}")))?;
    let mut buf_len = 0u32;
    let mut data_ptr: *mut u8 = std::ptr::null_mut();
    unsafe {
        lock.GetDataPointer(&mut buf_len, &mut data_ptr)
            .map_err(|e| err(format!("GetDataPointer: {e}")))?;
    }
    if data_ptr.is_null() {
        return Err(err("WIC pixel buffer pointer was null".to_string()));
    }

    let out_stride = w * 4;
    let mut out = vec![0u8; (out_stride as usize) * (h as usize)];
    // SAFETY: `data_ptr` is valid for `buf_len` bytes while `lock` is alive.
    let src = unsafe { std::slice::from_raw_parts(data_ptr, buf_len as usize) };
    for y in 0..h as usize {
        let s = y * (stride as usize);
        let d = y * (out_stride as usize);
        out[d..d + out_stride as usize].copy_from_slice(&src[s..s + out_stride as usize]);
        // Force opaque alpha after flattening so PNG/DIB displays crisply everywhere.
        for px in out[d..d + out_stride as usize].as_chunks_mut::<4>().0 {
            px[3] = 0xFF;
        }
    }

    Ok(PixelBuffer::from_bgra(w, h, out_stride, out)?)
}

fn auto_sync_clipboard(state: &mut EditorState) {
    match render_final_to_pixel_buffer(state)
        .and_then(|img| (state.on_copy)(&img, state.beautifier))
    {
        Ok(()) => {
            let bg_tag = if state.beautifier.enabled {
                format!("BG: {}", state.beautifier.preset.display_name())
            } else {
                "BG: Tắt".to_string()
            };
            state.status_message = format!(
                "Auto-copied ✓  •  {}×{}  •  {bg_tag} (phím G đổi màu nền)  •  Ctrl+V dán ngay",
                state.base_image.width(),
                state.base_image.height()
            );
        }
        Err(err) => {
            state.status_message = format!("Copy failed: {err}");
        }
    }
}

fn commit_active_text_if_any(state: &mut EditorState) {
    if let Some(active) = state.active_text.take() {
        if !active.text.trim().is_empty() {
            state.canvas.push(AnnotationShape::Text {
                position: active.position,
                text: active.text,
                color: active.color,
                font_size: 20.0,
                with_backdrop: true,
            });
            auto_sync_clipboard(state);
        }
    }
}

unsafe extern "system" fn editor_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = EDITOR_PTR.with(|slot| {
        let Some(ptr) = *slot.borrow() else {
            return false;
        };
        let state = unsafe { &mut *ptr };

        match msg {
            WM_ERASEBKGND => true,
            WM_SIZE => {
                let w = (lparam.0 & 0xFFFF) as u32;
                let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
                if w > 0 && h > 0 {
                    state.client_w = w as f32 / state.dpi_scale;
                    state.client_h = h as f32 / state.dpi_scale;
                    let _ = unsafe {
                        state.gfx.rt.Resize(&D2D_SIZE_U {
                            width: w,
                            height: h,
                        })
                    };
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                true
            }
            WM_SETCURSOR => {
                // Show crosshair cursor when hovering over the editable image canvas.
                let mut pt = windows::Win32::Foundation::POINT::default();
                if unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) }.is_ok()
                {
                    let _ = unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt) };
                    let vp = compute_viewport(state);
                    let in_img = client_to_image_point(
                        &vp,
                        pt.x as f32 / state.dpi_scale,
                        pt.y as f32 / state.dpi_scale,
                        state.base_image.width(),
                        state.base_image.height(),
                    )
                    .is_some();
                    if in_img {
                        if let Ok(cross) = unsafe { LoadCursorW(None, IDC_CROSS) } {
                            unsafe { windows::Win32::UI::WindowsAndMessaging::SetCursor(cross) };
                            return true;
                        }
                    }
                }
                false
            }
            WM_LBUTTONDOWN => {
                let cx = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
                let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;

                if let Some(hit) = hit_toolbar(state.client_w, cx, cy) {
                    commit_active_text_if_any(state);
                    if hit == ToolbarHit::SizeSlider {
                        if let Some((sr, _)) = toolbar_layout(state.client_w)
                            .into_iter()
                            .find(|(_, h)| *h == ToolbarHit::SizeSlider)
                        {
                            state.stroke_width = stroke_from_slider_x(sr, cx);
                            state.dragging_slider = true;
                            state.status_message = format!(
                                "Độ dày nét: {}px  (kéo thanh trượt, cuộn chuột hoặc bấm [ / ])",
                                state.stroke_width as u32
                            );
                            unsafe { SetCapture(hwnd) };
                        }
                    } else {
                        handle_toolbar_click(hwnd, state, hit);
                    }
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                    return true;
                }

                let vp = compute_viewport(state);
                if let Some(img_pt) = client_to_image_point(
                    &vp,
                    cx,
                    cy,
                    state.base_image.width(),
                    state.base_image.height(),
                ) {
                    commit_active_text_if_any(state);
                    let color = active_color(state);
                    match state.active_tool {
                        ToolKind::Text => {
                            state.active_text = Some(ActiveTextInput {
                                position: img_pt,
                                text: String::new(),
                                color,
                            });
                            state.status_message =
                                "Đang gõ phụ đề (hỗ trợ tiếng Việt) — Enter: Xong  |  Esc: Hủy"
                                    .to_string();
                        }
                        ToolKind::StepBadge => {
                            state.canvas.push_next_step_badge(
                                img_pt,
                                color,
                                effective_badge_radius(state.stroke_width),
                            );
                            auto_sync_clipboard(state);
                        }
                        ToolKind::Freehand => {
                            state.dragging = true;
                            state.draft_shape = Some(AnnotationShape::Freehand {
                                points: vec![img_pt],
                                color,
                                thickness: state.stroke_width,
                            });
                            unsafe { SetCapture(hwnd) };
                        }
                        ToolKind::Highlighter => {
                            state.dragging = true;
                            state.draft_shape = Some(AnnotationShape::Highlighter {
                                points: vec![img_pt],
                                color,
                                thickness: effective_highlight_width(state.stroke_width),
                            });
                            unsafe { SetCapture(hwnd) };
                        }
                        ToolKind::Arrow => {
                            state.dragging = true;
                            state.draft_shape = Some(AnnotationShape::Arrow {
                                start: img_pt,
                                end: img_pt,
                                color,
                                thickness: state.stroke_width,
                            });
                            unsafe { SetCapture(hwnd) };
                        }
                        ToolKind::Rectangle => {
                            state.dragging = true;
                            state.drag_origin = img_pt;
                            state.draft_shape = Some(AnnotationShape::Rectangle {
                                rect: Rect::new(img_pt.x, img_pt.y, 0, 0),
                                color,
                                thickness: state.stroke_width,
                            });
                            unsafe { SetCapture(hwnd) };
                        }
                        ToolKind::Ellipse => {
                            state.dragging = true;
                            state.drag_origin = img_pt;
                            state.draft_shape = Some(AnnotationShape::Ellipse {
                                rect: Rect::new(img_pt.x, img_pt.y, 0, 0),
                                color,
                                thickness: state.stroke_width,
                            });
                            unsafe { SetCapture(hwnd) };
                        }
                        ToolKind::Blur => {
                            state.dragging = true;
                            state.drag_origin = img_pt;
                            state.draft_shape = Some(AnnotationShape::Blur {
                                rect: Rect::new(img_pt.x, img_pt.y, 0, 0),
                                block_size: effective_blur_block(state.stroke_width),
                            });
                            unsafe { SetCapture(hwnd) };
                        }
                        ToolKind::Spotlight => {
                            state.dragging = true;
                            state.drag_origin = img_pt;
                            state.draft_shape = Some(AnnotationShape::Spotlight {
                                rect: Rect::new(img_pt.x, img_pt.y, 0, 0),
                            });
                            unsafe { SetCapture(hwnd) };
                        }
                    }
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                true
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as i32;
                let step = if delta > 0 { 1.0 } else { -1.0 };
                state.stroke_width = (state.stroke_width + step).clamp(MIN_STROKE, MAX_STROKE);
                state.status_message = format!(
                    "Độ dày nét: {}px  (Pen / Box / Arrow / Highlight)",
                    state.stroke_width as u32
                );
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_MOUSEMOVE => {
                if state.dragging_slider {
                    let cx = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
                    if let Some((sr, _)) = toolbar_layout(state.client_w)
                        .into_iter()
                        .find(|(_, h)| *h == ToolbarHit::SizeSlider)
                    {
                        state.stroke_width = stroke_from_slider_x(sr, cx);
                        state.status_message = format!(
                            "Độ dày nét: {}px  (Pen / Box / Arrow / Highlight)",
                            state.stroke_width as u32
                        );
                        let _ = unsafe { InvalidateRect(hwnd, None, false) };
                    }
                    return true;
                }
                if !state.dragging {
                    return false;
                }
                let cx = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
                let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
                let vp = compute_viewport(state);
                let pt = client_to_image_point_clamped(
                    &vp,
                    cx,
                    cy,
                    state.base_image.width(),
                    state.base_image.height(),
                );

                let mut is_blur = false;
                if let Some(ref mut draft) = state.draft_shape {
                    match draft {
                        AnnotationShape::Freehand { points, .. }
                        | AnnotationShape::Highlighter { points, .. }
                            if points.last().copied() != Some(pt) =>
                        {
                            points.push(pt);
                        }
                        AnnotationShape::Arrow { end, .. } => *end = pt,
                        AnnotationShape::Rectangle { rect, .. }
                        | AnnotationShape::Ellipse { rect, .. }
                        | AnnotationShape::Spotlight { rect } => {
                            *rect = Rect::from_points(state.drag_origin, pt);
                        }
                        AnnotationShape::Blur { rect, .. } => {
                            *rect = Rect::from_points(state.drag_origin, pt);
                            is_blur = true;
                        }
                        _ => {}
                    }
                }
                if is_blur {
                    refresh_display_bitmap(state);
                }
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_LBUTTONUP => {
                if state.dragging_slider {
                    state.dragging_slider = false;
                    let _ = unsafe { ReleaseCapture() };
                    return true;
                }
                if !state.dragging {
                    return false;
                }
                state.dragging = false;
                let _ = unsafe { ReleaseCapture() };

                if let Some(draft) = state.draft_shape.take() {
                    let keep = match &draft {
                        AnnotationShape::Rectangle { rect, .. }
                        | AnnotationShape::Ellipse { rect, .. }
                        | AnnotationShape::Blur { rect, .. }
                        | AnnotationShape::Spotlight { rect } => {
                            rect.width >= 3 && rect.height >= 3
                        }
                        AnnotationShape::Arrow { start, end, .. } => {
                            (end.x - start.x).abs() + (end.y - start.y).abs() >= 4
                        }
                        _ => true,
                    };
                    if keep {
                        let needs_blur_refresh = matches!(draft, AnnotationShape::Blur { .. });
                        state.canvas.push(draft);
                        if needs_blur_refresh {
                            refresh_display_bitmap(state);
                        }
                        auto_sync_clipboard(state);
                    }
                }
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_RBUTTONUP => {
                let cx = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
                let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
                if hit_toolbar(state.client_w, cx, cy) == Some(ToolbarHit::ToggleBg) {
                    state.beautifier.enabled = true;
                    state.beautifier.preset = state.beautifier.preset.next();
                    auto_sync_clipboard(state);
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                    return true;
                }
                false
            }
            WM_CHAR => {
                if let Some(ref mut active) = state.active_text {
                    let code = wparam.0 as u32;
                    if let Some(ch) = char::from_u32(code) {
                        match ch {
                            '\x08' => {
                                active.text.pop();
                            }
                            '\r' => {
                                commit_active_text_if_any(state);
                            }
                            '\x1b' => {
                                state.active_text = None;
                                state.status_message = "Đã hủy nhập chữ".to_string();
                            }
                            c if !c.is_control() => {
                                active.text.push(c);
                            }
                            _ => {}
                        }
                        let _ = unsafe { InvalidateRect(hwnd, None, false) };
                    }
                    return true;
                }
                false
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                let ctrl = is_key_down(i32::from(VK_CONTROL.0));

                if state.active_text.is_some() {
                    if vk == VK_ESCAPE.0 {
                        state.active_text = None;
                        let _ = unsafe { InvalidateRect(hwnd, None, false) };
                        return true;
                    }
                    if vk == VK_RETURN.0 {
                        commit_active_text_if_any(state);
                        let _ = unsafe { InvalidateRect(hwnd, None, false) };
                        return true;
                    }
                    return false;
                }

                if ctrl {
                    match vk {
                        x if x == b'Z' as u16 => {
                            handle_toolbar_click(hwnd, state, ToolbarHit::Undo)
                        }
                        x if x == b'Y' as u16 => {
                            handle_toolbar_click(hwnd, state, ToolbarHit::Redo)
                        }
                        x if x == b'C' as u16 => {
                            handle_toolbar_click(hwnd, state, ToolbarHit::Copy)
                        }
                        x if x == b'S' as u16 => {
                            handle_toolbar_click(hwnd, state, ToolbarHit::Save)
                        }
                        _ => return false,
                    }
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                    return true;
                }

                match vk {
                    x if x == VK_ESCAPE.0 => {
                        let _ = unsafe { DestroyWindow(hwnd) };
                    }
                    x if x == b'P' as u16 => state.active_tool = ToolKind::Freehand,
                    x if x == b'H' as u16 => state.active_tool = ToolKind::Highlighter,
                    x if x == b'A' as u16 => state.active_tool = ToolKind::Arrow,
                    x if x == b'R' as u16 => state.active_tool = ToolKind::Rectangle,
                    x if x == b'T' as u16 => state.active_tool = ToolKind::Text,
                    x if x == b'N' as u16 => state.active_tool = ToolKind::StepBadge,
                    x if x == b'B' as u16 => state.active_tool = ToolKind::Blur,
                    x if x == b'S' as u16 => state.active_tool = ToolKind::Spotlight,
                    x if x == b'G' as u16 => {
                        state.beautifier.enabled = true;
                        state.beautifier.preset = state.beautifier.preset.next();
                        auto_sync_clipboard(state);
                    }
                    0xDB => {
                        // '[' key: decrease border/line thickness
                        state.stroke_width = (state.stroke_width - 1.0).max(MIN_STROKE);
                        state.status_message =
                            format!("Độ dày nét: {}px", state.stroke_width as u32);
                    }
                    0xDD => {
                        // ']' key: increase border/line thickness
                        state.stroke_width = (state.stroke_width + 1.0).min(MAX_STROKE);
                        state.status_message =
                            format!("Độ dày nét: {}px", state.stroke_width as u32);
                    }
                    _ => return false,
                }
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                    paint_editor(state);
                    let _ = EndPaint(hwnd, &ps);
                }
                true
            }
            WM_CLOSE => {
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                true
            }
            _ => false,
        }
    });

    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

fn handle_toolbar_click(hwnd: HWND, state: &mut EditorState, hit: ToolbarHit) {
    match hit {
        ToolbarHit::NewCapture => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.hooks.on_trigger_action)(AppAction::CaptureRegion);
        }
        ToolbarHit::SwitchRecordVideo => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.hooks.on_trigger_action)(AppAction::RecordRegion);
        }
        ToolbarHit::SwitchScrollCapture => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.hooks.on_trigger_action)(AppAction::CaptureScrolling);
        }
        ToolbarHit::SwitchOcr => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.hooks.on_trigger_action)(AppAction::OcrRegion);
        }
        ToolbarHit::Tool(tool) => {
            state.active_tool = tool;
            // Smart default: switch to yellow when selecting Highlighter if currently white.
            if tool == ToolKind::Highlighter && state.active_color_idx == 5 {
                state.active_color_idx = 1;
            }
            state.status_message = match tool {
                ToolKind::Text => {
                    "Click vào vị trí bất kỳ trên ảnh rồi gõ chữ phụ đề (tiếng Việt) → Enter"
                        .to_string()
                }
                ToolKind::Highlighter => {
                    "Highlight — chọn chấm màu (Vàng / Xanh / Đỏ) rồi quét lên ảnh".to_string()
                }
                ToolKind::StepBadge => format!(
                    "Đánh số bước — click lên ảnh để đóng dấu số #{}",
                    state.canvas.next_step_number()
                ),
                _ => format!("Đang chọn công cụ: {}", tool.label()),
            };
        }
        ToolbarHit::Color(idx) => {
            if idx < PALETTE_COLORS.len() {
                state.active_color_idx = idx;
            }
        }
        ToolbarHit::SizeSlider => {}
        ToolbarHit::ToggleBg => {
            state.beautifier.enabled = !state.beautifier.enabled;
            auto_sync_clipboard(state);
        }
        ToolbarHit::BgPreset(idx) => {
            if let Some(&preset) = BackgroundPreset::ALL.get(idx) {
                state.beautifier.enabled = true;
                state.beautifier.preset = preset;
                auto_sync_clipboard(state);
            }
        }
        ToolbarHit::SmartRedact => match (state.hooks.on_smart_redact)(&state.base_image) {
            Ok(rects) if !rects.is_empty() => {
                let count = rects.len();
                for rect in rects {
                    state.canvas.push(AnnotationShape::Blur {
                        rect,
                        block_size: 12,
                    });
                }
                refresh_display_bitmap(state);
                auto_sync_clipboard(state);
                state.status_message = format!(
                        "Đã che tự động {count} vùng nhạy cảm (Email/SĐT/IP/Key) ✓ — Ctrl+Z để hoàn tác"
                    );
            }
            Ok(_) => {
                state.status_message =
                    "Không phát hiện Email / SĐT / IP / API Key nào trong ảnh.".to_string();
            }
            Err(e) => {
                state.status_message = format!("Smart Redact lỗi: {e}");
            }
        },
        ToolbarHit::ScanQr => match (state.hooks.on_scan_qr)(&state.base_image) {
            Ok(codes) if !codes.is_empty() => {
                let first = &codes[0];
                let preview: String = first.chars().take(64).collect();
                state.status_message = format!("Đã quét & Copy QR ✓  →  {preview}");
            }
            Ok(_) => {
                state.status_message = "Không tìm thấy mã QR nào trong ảnh.".to_string();
            }
            Err(e) => {
                state.status_message = format!("Lỗi quét QR: {e}");
            }
        },
        ToolbarHit::Pin => {
            match render_final_to_pixel_buffer(state)
                .and_then(|img| (state.hooks.on_pin_image)(img))
            {
                Ok(()) => {
                    state.status_message =
                        "Đã ghim ảnh lên màn hình ✓ (Lăn chuột: Zoom • Ctrl+Lăn: Mờ • G: Ghost xuyên chuột)"
                            .to_string();
                }
                Err(e) => {
                    state.status_message = format!("Lỗi ghim ảnh: {e}");
                }
            }
        }
        ToolbarHit::Undo => {
            if state.canvas.undo() {
                refresh_display_bitmap(state);
                auto_sync_clipboard(state);
            }
        }
        ToolbarHit::Redo => {
            if state.canvas.redo() {
                refresh_display_bitmap(state);
                auto_sync_clipboard(state);
            }
        }
        ToolbarHit::Copy => {
            auto_sync_clipboard(state);
        }
        ToolbarHit::Save => {
            match render_final_to_pixel_buffer(state)
                .and_then(|img| (state.on_save)(&img, state.beautifier))
            {
                Ok(path) => {
                    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("saved");
                    state.status_message =
                        format!("Saved ✓  →  {name}  (trong Pictures\\skyfSnap)");
                }
                Err(err) => {
                    state.status_message = format!("Save failed: {err}");
                }
            }
        }
        ToolbarHit::Settings => {
            (state.hooks.on_open_settings)();
        }
    }
}

unsafe fn paint_editor(state: &EditorState) {
    let rt = &state.gfx.rt;
    let cw = state.client_w;
    let ch = state.client_h;
    let vp = compute_viewport(state);
    let is_light = state.theme == AppTheme::Light;

    let bg = if is_light {
        make_brush(rt, 0.945, 0.957, 0.976, 1.0) // #F1F4F9 soft light canvas
    } else {
        make_brush(rt, 0.08, 0.09, 0.12, 1.0)
    };
    let bar_bg = if is_light {
        make_brush(rt, 1.0, 1.0, 1.0, 1.0) // Crisp white toolbar
    } else {
        make_brush(rt, 0.11, 0.13, 0.17, 1.0)
    };
    let divider = if is_light {
        make_brush(rt, 0.87, 0.90, 0.94, 1.0) // #DDE5F0 subtle border
    } else {
        make_brush(rt, 0.22, 0.25, 0.32, 1.0)
    };
    let btn_idle = if is_light {
        make_brush(rt, 0.935, 0.948, 0.968, 1.0) // #EFF2F7 pill button
    } else {
        make_brush(rt, 0.17, 0.19, 0.25, 1.0)
    };
    let btn_active = make_brush(rt, 0.01, 0.52, 0.80, 1.0); // #0284C7 vibrant sky blue
    let rec_btn = make_brush(rt, 0.88, 0.14, 0.28, 1.0); // #E11D48 vivid record red
    let save_btn = make_brush(rt, 0.06, 0.72, 0.48, 1.0); // #10B981 emerald green
    let fg_primary = if is_light {
        make_brush(rt, 0.09, 0.13, 0.20, 1.0) // #172133 crisp dark slate
    } else {
        make_brush(rt, 0.95, 0.97, 1.0, 1.0)
    };
    let muted = if is_light {
        make_brush(rt, 0.36, 0.43, 0.53, 1.0)
    } else {
        make_brush(rt, 0.68, 0.74, 0.84, 1.0)
    };
    let on_accent = make_brush(rt, 1.0, 1.0, 1.0, 1.0);
    let ring_color = if is_light {
        make_brush(rt, 0.09, 0.13, 0.20, 1.0)
    } else {
        make_brush(rt, 1.0, 1.0, 1.0, 1.0)
    };

    unsafe {
        rt.BeginDraw();

        // 1. Background
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: cw,
                bottom: ch,
            },
            &bg,
        );

        // 2. Top 2-Row Toolbar
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: cw,
                bottom: TOOLBAR_H,
            },
            &bar_bg,
        );
        rt.DrawLine(
            D2D_POINT_2F {
                x: 0.0,
                y: TOOLBAR_ROW1_H,
            },
            D2D_POINT_2F {
                x: cw,
                y: TOOLBAR_ROW1_H,
            },
            &divider,
            1.0,
            None,
        );
        rt.DrawLine(
            D2D_POINT_2F {
                x: 0.0,
                y: TOOLBAR_H,
            },
            D2D_POINT_2F {
                x: cw,
                y: TOOLBAR_H,
            },
            &divider,
            1.0,
            None,
        );

        for (rect, hit) in toolbar_layout(cw) {
            match hit {
                ToolbarHit::NewCapture => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_active,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &on_accent,
                        "+ Chụp mới",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::SwitchRecordVideo => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &rec_btn,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &on_accent,
                        "● Quay Video",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::SwitchScrollCapture => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &fg_primary,
                        "Cuộn trang",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::SwitchOcr => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &fg_primary,
                        "OCR",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::Tool(tool) => {
                    let is_sel = tool == state.active_tool;
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        if is_sel { &btn_active } else { &btn_idle },
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        if is_sel { &on_accent } else { &fg_primary },
                        tool.label(),
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::Color(idx) => {
                    let c = PALETTE_COLORS[idx];
                    let swatch = make_brush(
                        rt,
                        f32::from(c.r) / 255.0,
                        f32::from(c.g) / 255.0,
                        f32::from(c.b) / 255.0,
                        1.0,
                    );
                    let ellipse = D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: (rect.left + rect.right) * 0.5,
                            y: (rect.top + rect.bottom) * 0.5,
                        },
                        radiusX: 8.5,
                        radiusY: 8.5,
                    };
                    rt.FillEllipse(&ellipse, &swatch);
                    if idx == state.active_color_idx {
                        rt.DrawEllipse(&ellipse, &ring_color, 2.2, None);
                    } else if is_light && idx == 5 {
                        rt.DrawEllipse(&ellipse, &divider, 1.2, None);
                    }
                }
                ToolbarHit::SizeSlider => {
                    // Paint-style horizontal draggable stroke width slider + live px badge
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    let track_l = rect.left + 8.0;
                    let track_r = (rect.right - 36.0).max(track_l + 10.0);
                    let mid_y = (rect.top + rect.bottom) * 0.5;
                    let thumb_x = slider_thumb_x(rect, state.stroke_width);

                    // Inactive track
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: track_l,
                                top: mid_y - 2.5,
                                right: track_r,
                                bottom: mid_y + 2.5,
                            },
                            radiusX: 2.5,
                            radiusY: 2.5,
                        },
                        &divider,
                    );
                    // Active filled track up to thumb
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: track_l,
                                top: mid_y - 2.5,
                                right: thumb_x,
                                bottom: mid_y + 2.5,
                            },
                            radiusX: 2.5,
                            radiusY: 2.5,
                        },
                        &btn_active,
                    );
                    // Draggable thumb circle
                    let thumb = D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: thumb_x,
                            y: mid_y,
                        },
                        radiusX: 6.5,
                        radiusY: 6.5,
                    };
                    rt.FillEllipse(&thumb, &on_accent);
                    rt.DrawEllipse(&thumb, &btn_active, 2.0, None);

                    // Live numeric px readout on the right of the slider
                    let px_label = format!("{}px", state.stroke_width as u32);
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &fg_primary,
                        &px_label,
                        D2D_RECT_F {
                            left: rect.right - 34.0,
                            top: rect.top + 6.0,
                            right: rect.right - 2.0,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::ToggleBg => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 6.0,
                            radiusY: 6.0,
                        },
                        if state.beautifier.enabled {
                            &btn_active
                        } else {
                            &btn_idle
                        },
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        if state.beautifier.enabled {
                            &on_accent
                        } else {
                            &fg_primary
                        },
                        "BG",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::BgPreset(idx) => {
                    if let Some(&preset) = BackgroundPreset::ALL.get(idx) {
                        let rr = D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 5.0,
                            radiusY: 5.0,
                        };
                        if preset.is_transparent() {
                            let white = make_brush(rt, 1.0, 1.0, 1.0, 1.0);
                            let gray = make_brush(rt, 0.80, 0.84, 0.90, 1.0);
                            rt.FillRoundedRectangle(&rr, &white);
                            let mx = (rect.left + rect.right) * 0.5;
                            let my = (rect.top + rect.bottom) * 0.5;
                            rt.FillRectangle(
                                &D2D_RECT_F {
                                    left: rect.left + 2.0,
                                    top: rect.top + 2.0,
                                    right: mx,
                                    bottom: my,
                                },
                                &gray,
                            );
                            rt.FillRectangle(
                                &D2D_RECT_F {
                                    left: mx,
                                    top: my,
                                    right: rect.right - 2.0,
                                    bottom: rect.bottom - 2.0,
                                },
                                &gray,
                            );
                        } else {
                            let (c0, _) = preset.gradient_stops();
                            let sb = make_brush_rgba(rt, c0, 1.0);
                            rt.FillRoundedRectangle(&rr, &sb);
                        }
                        if state.beautifier.enabled && state.beautifier.preset == preset {
                            rt.DrawRoundedRectangle(&rr, &ring_color, 2.2, None);
                        } else {
                            rt.DrawRoundedRectangle(&rr, &divider, 1.0, None);
                        }
                    }
                }
                ToolbarHit::SmartRedact => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &fg_primary,
                        "Che PII",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::ScanQr => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &fg_primary,
                        "Quét QR",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::Pin => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &fg_primary,
                        "Ghim ảnh",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::Undo => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        if state.canvas.can_undo() {
                            &fg_primary
                        } else {
                            &muted
                        },
                        "Undo",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::Redo => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        if state.canvas.can_redo() {
                            &fg_primary
                        } else {
                            &muted
                        },
                        "Redo",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::Copy => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_active,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &on_accent,
                        "Copy",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::Save => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &save_btn,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &on_accent,
                        "Save",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
                ToolbarHit::Settings => {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &btn_idle,
                    );
                    draw_text_d2d(
                        rt,
                        &state.gfx.font_btn,
                        &fg_primary,
                        "Cài đặt",
                        D2D_RECT_F {
                            left: rect.left,
                            top: rect.top + 6.0,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                    );
                }
            }
        }

        // 3. Showcase Background (Rounded outer corners OR transparent checkerboard) + Soft Shadow
        if state.beautifier.enabled {
            let (pad_x, pad_y) = state
                .beautifier
                .resolved_padding(state.base_image.width(), state.base_image.height());
            let out_w = state.base_image.width() + pad_x * 2;
            let out_h = state.base_image.height() + pad_y * 2;
            let outer_rad = state.beautifier.resolved_outer_radius(out_w, out_h) * vp.scale;
            let outer_rr = D2D1_ROUNDED_RECT {
                rect: vp.backdrop,
                radiusX: outer_rad,
                radiusY: outer_rad,
            };

            if state.beautifier.preset.is_transparent() {
                // Subtle checkerboard inside rounded preview area to signify transparency
                let check_a = make_brush(rt, 0.99, 0.99, 1.0, 1.0);
                let check_b = make_brush(rt, 0.90, 0.92, 0.95, 1.0);
                rt.FillRoundedRectangle(&outer_rr, &check_a);
                rt.PushAxisAlignedClip(
                    &vp.backdrop,
                    windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                );
                let cell = 14.0_f32;
                let mut y = vp.backdrop.top;
                let mut row = 0u32;
                while y < vp.backdrop.bottom {
                    let mut x = vp.backdrop.left;
                    let mut col = row % 2;
                    while x < vp.backdrop.right {
                        if col % 2 == 1 {
                            rt.FillRectangle(
                                &D2D_RECT_F {
                                    left: x,
                                    top: y,
                                    right: (x + cell).min(vp.backdrop.right),
                                    bottom: (y + cell).min(vp.backdrop.bottom),
                                },
                                &check_b,
                            );
                        }
                        x += cell;
                        col += 1;
                    }
                    y += cell;
                    row += 1;
                }
                rt.PopAxisAlignedClip();
                rt.DrawRoundedRectangle(&outer_rr, &divider, 1.2, None);
            } else {
                let (c0, c1) = state.beautifier.preset.gradient_stops();
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: D2D1_COLOR_F {
                            r: f32::from(c0.r) / 255.0,
                            g: f32::from(c0.g) / 255.0,
                            b: f32::from(c0.b) / 255.0,
                            a: 1.0,
                        },
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: D2D1_COLOR_F {
                            r: f32::from(c1.r) / 255.0,
                            g: f32::from(c1.g) / 255.0,
                            b: f32::from(c1.b) / 255.0,
                            a: 1.0,
                        },
                    },
                ];
                if let Ok(stop_col) =
                    rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                {
                    let grad_props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: D2D_POINT_2F {
                            x: vp.backdrop.left,
                            y: vp.backdrop.top,
                        },
                        endPoint: D2D_POINT_2F {
                            x: vp.backdrop.right,
                            y: vp.backdrop.bottom,
                        },
                    };
                    if let Ok(grad_brush) =
                        rt.CreateLinearGradientBrush(&grad_props, None, &stop_col)
                    {
                        rt.FillRoundedRectangle(&outer_rr, &grad_brush);
                    }
                }
            }

            // Layered soft shadow under the floating screenshot card
            if state.beautifier.shadow {
                let rad = state
                    .beautifier
                    .resolved_radius(state.base_image.width(), state.base_image.height())
                    * vp.scale;
                for layer in 0..4 {
                    let expand = (layer as f32) * 3.5 * vp.scale.max(0.6);
                    let dy = (6.0 + layer as f32 * 2.5) * vp.scale.max(0.6);
                    let shadow_brush = make_brush(rt, 0.0, 0.0, 0.0, 0.11 - layer as f32 * 0.02);
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: vp.dst.left - expand,
                                top: vp.dst.top + dy - expand * 0.5,
                                right: vp.dst.right + expand,
                                bottom: vp.dst.bottom + dy + expand,
                            },
                            radiusX: rad + expand * 0.5,
                            radiusY: rad + expand * 0.5,
                        },
                        &shadow_brush,
                    );
                }
            }
        }

        // Clip image + annotations with smooth rounded corners even when Showcase BG is off.
        let rounded_layer = if state.beautifier.enabled || state.beautifier.corner_radius > 0 {
            let rad = state
                .beautifier
                .resolved_radius(state.base_image.width(), state.base_image.height())
                * vp.scale;
            state
                .gfx
                .d2d_factory
                .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                    rect: vp.dst,
                    radiusX: rad,
                    radiusY: rad,
                })
                .ok()
        } else {
            None
        };

        if let Some(ref geo) = rounded_layer {
            let layer_params = windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS {
                contentBounds: vp.dst,
                geometricMask: std::mem::ManuallyDrop::new(Some(geo.clone().into())),
                maskAntialiasMode:
                    windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows::Foundation::Numerics::Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: windows::Win32::Graphics::Direct2D::D2D1_LAYER_OPTIONS_NONE,
            };
            rt.PushLayer(&layer_params, None);
            // Release ManuallyDrop reference cloned into `layer_params`? No, ManuallyDrop owns it; drop after PushLayer:
            let mut mask = layer_params.geometricMask;
            std::mem::ManuallyDrop::drop(&mut mask);
        } else {
            rt.PushAxisAlignedClip(
                &vp.dst,
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }

        rt.DrawBitmap(
            &state.gfx.display_bitmap,
            Some(&vp.dst),
            1.0,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            None,
        );
        draw_all_shapes_d2d(
            rt,
            &state.gfx.round_stroke,
            &state.gfx.font_subtitle,
            &state.gfx.font_badge,
            &vp,
            state.canvas.shapes(),
            state.draft_shape.as_ref(),
            state.active_text.as_ref(),
        );

        if rounded_layer.is_some() {
            rt.PopLayer();
            let rad = state
                .beautifier
                .resolved_radius(state.base_image.width(), state.base_image.height())
                * vp.scale;
            let rim = make_brush(rt, 1.0, 1.0, 1.0, 0.16);
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: vp.dst,
                    radiusX: rad,
                    radiusY: rad,
                },
                &rim,
                1.0,
                None,
            );
        } else {
            rt.PopAxisAlignedClip();
            rt.DrawRectangle(&vp.dst, &divider, 1.0, None);
        }

        // 4. Bottom Status Bar
        let status_top = ch - STATUSBAR_H;
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: status_top,
                right: cw,
                bottom: ch,
            },
            &bar_bg,
        );
        draw_text_d2d(
            rt,
            &state.gfx.font_ui,
            &muted,
            &state.status_message,
            D2D_RECT_F {
                left: 12.0,
                top: status_top + 6.0,
                right: cw - 12.0,
                bottom: ch,
            },
        );

        let _ = rt.EndDraw(None, None);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_all_shapes_d2d(
    rt: &ID2D1RenderTarget,
    round_stroke: &ID2D1StrokeStyle,
    font_subtitle: &IDWriteTextFormat,
    font_badge: &IDWriteTextFormat,
    vp: &ImageViewport,
    shapes: &[AnnotationShape],
    draft: Option<&AnnotationShape>,
    active_text: Option<&ActiveTextInput>,
) {
    let all_iter = shapes.iter().chain(draft);
    for shape in all_iter {
        // SAFETY: Caller guarantees `rt` is inside an active `BeginDraw`/`EndDraw` block.
        unsafe { draw_single_shape_d2d(rt, round_stroke, font_subtitle, font_badge, vp, shape) };
    }

    if let Some(active) = active_text {
        let preview_text = format!("{}|", active.text);
        let temp = AnnotationShape::Text {
            position: active.position,
            text: preview_text,
            color: active.color,
            font_size: 20.0,
            with_backdrop: true,
        };
        // SAFETY: Caller guarantees `rt` is inside an active `BeginDraw`/`EndDraw` block.
        unsafe { draw_single_shape_d2d(rt, round_stroke, font_subtitle, font_badge, vp, &temp) };
    }
}

unsafe fn draw_single_shape_d2d(
    rt: &ID2D1RenderTarget,
    round_stroke: &ID2D1StrokeStyle,
    font_subtitle: &IDWriteTextFormat,
    font_badge: &IDWriteTextFormat,
    vp: &ImageViewport,
    shape: &AnnotationShape,
) {
    let map_pt = |p: Point| D2D_POINT_2F {
        x: vp.dst.left + p.x as f32 * vp.scale,
        y: vp.dst.top + p.y as f32 * vp.scale,
    };
    let map_rect = |r: Rect| D2D_RECT_F {
        left: vp.dst.left + r.x as f32 * vp.scale,
        top: vp.dst.top + r.y as f32 * vp.scale,
        right: vp.dst.left + r.right() as f32 * vp.scale,
        bottom: vp.dst.top + r.bottom() as f32 * vp.scale,
    };

    unsafe {
        match shape {
            AnnotationShape::Spotlight { rect } => {
                let dim = make_brush(rt, 0.0, 0.0, 0.0, 0.56);
                let r = map_rect(*rect);
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: vp.dst.left,
                        top: vp.dst.top,
                        right: vp.dst.right,
                        bottom: r.top,
                    },
                    &dim,
                );
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: vp.dst.left,
                        top: r.bottom,
                        right: vp.dst.right,
                        bottom: vp.dst.bottom,
                    },
                    &dim,
                );
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: vp.dst.left,
                        top: r.top,
                        right: r.left,
                        bottom: r.bottom,
                    },
                    &dim,
                );
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: r.right,
                        top: r.top,
                        right: vp.dst.right,
                        bottom: r.bottom,
                    },
                    &dim,
                );
            }
            AnnotationShape::Blur { .. } => {
                // Already pixel-mosaic baked into `display_bitmap` / `blurred_base`.
            }
            AnnotationShape::Freehand {
                points,
                color,
                thickness,
            } => {
                let brush = make_brush_rgba(rt, *color, 1.0);
                let w = (*thickness * vp.scale).max(1.5);
                for pair in points.windows(2) {
                    rt.DrawLine(map_pt(pair[0]), map_pt(pair[1]), &brush, w, round_stroke);
                }
            }
            AnnotationShape::Highlighter {
                points,
                color,
                thickness,
            } => {
                let brush = make_brush_rgba(rt, *color, 0.40);
                let w = (*thickness * vp.scale).max(8.0);
                if points.len() == 1 {
                    let pt = map_pt(points[0]);
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: pt,
                            radiusX: w * 0.5,
                            radiusY: w * 0.5,
                        },
                        &brush,
                    );
                } else {
                    for pair in points.windows(2) {
                        rt.DrawLine(map_pt(pair[0]), map_pt(pair[1]), &brush, w, round_stroke);
                    }
                }
            }
            AnnotationShape::Rectangle {
                rect,
                color,
                thickness,
            } => {
                let brush = make_brush_rgba(rt, *color, 1.0);
                rt.DrawRectangle(
                    &map_rect(*rect),
                    &brush,
                    (*thickness * vp.scale).max(1.5),
                    round_stroke,
                );
            }
            AnnotationShape::Ellipse {
                rect,
                color,
                thickness,
            } => {
                let brush = make_brush_rgba(rt, *color, 1.0);
                let r = map_rect(*rect);
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: (r.left + r.right) * 0.5,
                            y: (r.top + r.bottom) * 0.5,
                        },
                        radiusX: (r.right - r.left) * 0.5,
                        radiusY: (r.bottom - r.top) * 0.5,
                    },
                    &brush,
                    (*thickness * vp.scale).max(1.5),
                    round_stroke,
                );
            }
            AnnotationShape::Arrow {
                start,
                end,
                color,
                thickness,
            } => {
                let brush = make_brush_rgba(rt, *color, 1.0);
                let p0 = map_pt(*start);
                let p1 = map_pt(*end);
                let w = (*thickness * vp.scale).max(2.0);
                rt.DrawLine(p0, p1, &brush, w, round_stroke);

                let dx = p1.x - p0.x;
                let dy = p1.y - p0.y;
                let len = (dx * dx + dy * dy).sqrt();
                if len >= 4.0 {
                    let ux = dx / len;
                    let uy = dy / len;
                    let head = (w * 4.5).clamp(11.0, 26.0);
                    let left = D2D_POINT_2F {
                        x: p1.x - head * (ux + uy * 0.48),
                        y: p1.y - head * (uy - ux * 0.48),
                    };
                    let right = D2D_POINT_2F {
                        x: p1.x - head * (ux - uy * 0.48),
                        y: p1.y - head * (uy + ux * 0.48),
                    };
                    rt.DrawLine(p1, left, &brush, w, round_stroke);
                    rt.DrawLine(p1, right, &brush, w, round_stroke);
                }
            }
            AnnotationShape::StepBadge {
                center,
                number,
                color,
                radius,
            } => {
                let c = map_pt(*center);
                let r = (*radius * vp.scale).max(10.0);
                let fill = make_brush_rgba(rt, *color, 1.0);
                let white = make_brush(rt, 1.0, 1.0, 1.0, 1.0);
                let ellipse = D2D1_ELLIPSE {
                    point: c,
                    radiusX: r,
                    radiusY: r,
                };
                rt.FillEllipse(&ellipse, &fill);
                rt.DrawEllipse(&ellipse, &white, 2.0, None);
                draw_text_d2d(
                    rt,
                    font_badge,
                    &white,
                    &number.to_string(),
                    D2D_RECT_F {
                        left: c.x - r,
                        top: c.y - r * 0.65,
                        right: c.x + r,
                        bottom: c.y + r,
                    },
                );
            }
            AnnotationShape::Text {
                position,
                text,
                color,
                font_size,
                with_backdrop,
            } => {
                let p = map_pt(*position);
                let approx_w = ((text.chars().count().max(1) as f32) * (*font_size * 0.62) + 20.0)
                    * vp.scale.max(0.7);
                let approx_h = (*font_size * 1.65) * vp.scale.max(0.7);
                let box_r = D2D_RECT_F {
                    left: p.x - 6.0,
                    top: p.y - 4.0,
                    right: (p.x + approx_w).min(vp.dst.right - 4.0),
                    bottom: (p.y + approx_h).min(vp.dst.bottom - 4.0),
                };
                if *with_backdrop {
                    let backdrop = make_brush(rt, 0.06, 0.07, 0.10, 0.84);
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: box_r,
                            radiusX: 5.0,
                            radiusY: 5.0,
                        },
                        &backdrop,
                    );
                }
                let fg = make_brush_rgba(rt, *color, 1.0);
                draw_text_d2d(
                    rt,
                    font_subtitle,
                    &fg,
                    text,
                    D2D_RECT_F {
                        left: box_r.left + 8.0,
                        top: box_r.top + 3.0,
                        right: box_r.right - 4.0,
                        bottom: box_r.bottom,
                    },
                );
            }
        }
    }
}

fn make_brush(rt: &ID2D1RenderTarget, r: f32, g: f32, b: f32, a: f32) -> ID2D1SolidColorBrush {
    unsafe { rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None) }
        .expect("D2D solid brush creation failed")
}

fn make_brush_rgba(rt: &ID2D1RenderTarget, c: ColorRgba, alpha: f32) -> ID2D1SolidColorBrush {
    make_brush(
        rt,
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        alpha,
    )
}

unsafe fn draw_text_d2d(
    rt: &ID2D1RenderTarget,
    font: &IDWriteTextFormat,
    brush: &ID2D1SolidColorBrush,
    text: &str,
    rect: D2D_RECT_F,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        rt.DrawText(
            &wide,
            font,
            &rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

fn is_key_down(vk: i32) -> bool {
    unsafe { (GetKeyState(vk) as u16 & 0x8000) != 0 }
}

struct SlotGuard;
impl Drop for SlotGuard {
    fn drop(&mut self) {
        EDITOR_PTR.with(|slot| *slot.borrow_mut() = None);
    }
}

struct ClassGuard {
    class_wide: Vec<u16>,
    hinstance: HINSTANCE,
}
impl Drop for ClassGuard {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterClassW(PCWSTR(self.class_wide.as_ptr()), self.hinstance) };
    }
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
