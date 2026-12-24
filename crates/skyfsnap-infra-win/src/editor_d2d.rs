//! Native Windows Direct2D + DirectWrite Preview & Vector Annotation Editor (`Win32PreviewEditor`).
//!
//! Opens immediately after capture (< 25ms) so users can inspect, draw freehand pen, highlight
//! (translucent yellow/green/red/blue), draw arrows/boxes, type Unicode/Vietnamese subtitles,
//! stamp auto-incrementing `1-2-3` badges, pixelate/blur sensitive areas, or spotlight regions.
//! Every edit automatically re-renders via WIC+Direct2D and syncs to the Clipboard for instant
//! `Ctrl+V` sharing into Zalo, Discord, Slack, and Telegram.

use skyfsnap_domain::i18n::tr;
use skyfsnap_domain::tf;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use crate::backdrop_d2d::{backdrop_brush, paint_shadow};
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
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1PathGeometry,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_WORD_WRAPPING_NO_WRAP,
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
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    SetTimer, ShowWindow, SystemParametersInfoW, TranslateMessage, UnregisterClassW, CS_DBLCLKS,
    CS_HREDRAW, CS_VREDRAW, IDC_ARROW, MINMAXINFO, MSG, SPI_GETWORKAREA, SW_SHOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND,
    WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CAPTION,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_SYSMENU, WS_THICKFRAME,
};

use crate::encode_wide;
use crate::load_app_icon;
use crate::memory::Win32MemoryTrimmer;
use crate::settings_d2d::{animations_disabled, apply_chrome};

#[path = "editor_objects.rs"]
mod objects;
#[path = "editor_view.rs"]
mod view;

use objects::Selection;
use view::{
    layout, paint_editor, sheet, tool_name, Anim, UiFonts, BOTTOM_H, CANVAS_PAD, MIN_CLIENT,
    RAIL_W, TOP_H,
};

/// Defined here to avoid enabling the whole `Win32_UI_Controls` feature.
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_FRAME: usize = 1;
const TIMER_STATUS: usize = 2;
const TIMER_RESTYLE: usize = 3;
const FRAME_MS: u32 = 15;
/// How long a message stays over the canvas before it gets out of the way.
const STATUS_VISIBLE: Duration = Duration::from_millis(4500);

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

const TOOLBAR_TOOLS: [ToolKind; 9] = [
    ToolKind::Select,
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
    /// Image pixels.
    font_size: f32,
    /// Existing annotation being rewritten, if any.
    editing: Option<usize>,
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
    ui: UiFonts,
    font_subtitle: IDWriteTextFormat,
    font_badge: IDWriteTextFormat,
}

struct EditorState {
    base_image: PixelBuffer,
    beautifier: BeautifierConfig,
    theme: AppTheme,
    canvas: AnnotationCanvas,
    selection: Selection,
    active_tool: ToolKind,
    active_color_idx: usize,
    stroke_width: f32,
    dragging_slider: bool,
    dragging: bool,
    drag_origin: Point,
    draft_shape: Option<AnnotationShape>,
    active_text: Option<ActiveTextInput>,
    status_message: String,
    /// Last message announced, so repeats can be told apart from new ones.
    status_shown: String,
    /// Announce the message again even if its wording did not change.
    status_fresh: bool,
    status_until: Option<Instant>,
    hover: Option<ToolbarHit>,
    anim: Anim,
    reduced_motion: bool,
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
    let title_wide = encode_wide(tr(
        "SkyfSnap — Xem trước & chỉnh sửa",
        "SkyfSnap — Preview & edit",
    ));

    let hmodule = unsafe { GetModuleHandleW(None) }
        .map_err(|e| ApplicationError::Overlay(format!("GetModuleHandleW: {e}")))?;
    let hinstance = HINSTANCE(hmodule.0);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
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
    let work = work_area();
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
    let desired_h = (content_h + (TOP_H + BOTTOM_H) as i32 + 76).clamp(500, max_h);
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
    let dpi = apply_chrome(hwnd, theme);
    let dpi_scale = dpi / 96.0;
    let min_phys_w = ((960.0 * dpi_scale) as i32).min(max_w);
    let min_phys_h = ((540.0 * dpi_scale) as i32).min(max_h);
    let chrome_w = ((RAIL_W + CANVAS_PAD * 2.0 + 30.0) * dpi_scale) as i32;
    let chrome_h = ((TOP_H + BOTTOM_H + CANVAS_PAD * 2.0 + 44.0) * dpi_scale) as i32;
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
        tf!(
            "Đã lưu {} và sao chép, bấm Ctrl+V để dán",
            "Saved {} and copied, press Ctrl+V to paste",
            p.file_name().and_then(|s| s.to_str()).unwrap_or("file")
        )
    } else if copied_initial {
        tr(
            "Đã sao chép, bấm Ctrl+V để dán. Vẽ thêm sẽ tự sao chép lại",
            "Copied, press Ctrl+V to paste. Edits are copied automatically",
        )
        .to_string()
    } else {
        tr(
            "Bấm Ctrl+C để sao chép, Ctrl+S để lưu",
            "Press Ctrl+C to copy, Ctrl+S to save",
        )
        .to_string()
    };

    let mut state = EditorState {
        base_image,
        beautifier,
        theme,
        canvas: AnnotationCanvas::new(),
        selection: Selection::default(),
        active_tool: ToolKind::Highlighter, // Start with Highlighter ready (user's favorite!)
        active_color_idx: 1,                // Yellow highlight by default
        stroke_width: 4.0,                  // Paint-style slider (1px..24px)
        dragging_slider: false,
        dragging: false,
        drag_origin: Point::default(),
        draft_shape: None,
        active_text: None,
        status_message,
        status_shown: String::new(),
        status_fresh: true,
        status_until: None,
        hover: None,
        anim: Anim::target(ToolKind::Highlighter, false, beautifier.enabled),
        reduced_motion: animations_disabled(),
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
        let _ = SetTimer(hwnd, TIMER_FRAME, FRAME_MS, None);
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

fn work_area() -> RECT {
    let mut work = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    work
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

    let ui = UiFonts::new(&dwrite).map_err(|e| err(format!("CreateTextFormat: {e}")))?;
    let font_subtitle = make_font(&dwrite, 20.0, DWRITE_FONT_WEIGHT_BOLD, false)?;
    let font_badge = make_font(&dwrite, 14.0, DWRITE_FONT_WEIGHT_BOLD, true)?;

    Ok(EditorGfx {
        d2d_factory,
        rt,
        display_bitmap,
        round_stroke,
        ui,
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
    let area = sheet(state.client_w, state.client_h);
    let avail_w = (area.right - area.left - CANVAS_PAD * 2.0).max(1.0);
    let avail_h = (area.bottom - area.top - CANVAS_PAD * 2.0).max(1.0);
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
    let outer_left = area.left + CANVAS_PAD + (avail_w - outer_w) * 0.5;
    let outer_top = area.top + CANVAS_PAD + (avail_h - outer_h) * 0.5;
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

fn hit_toolbar(state: &EditorState, x: f32, y: f32) -> Option<ToolbarHit> {
    layout(state.client_w, state.client_h)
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
            &state.gfx.ui.dwrite,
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
    state.status_fresh = true;
    match render_final_to_pixel_buffer(state)
        .and_then(|img| (state.on_copy)(&img, state.beautifier))
    {
        Ok(()) => {
            state.status_message = tr(
                "Đã sao chép, bấm Ctrl+V để dán",
                "Copied, press Ctrl+V to paste",
            )
            .to_string();
        }
        Err(err) => {
            state.status_message = tf!("Lỗi sao chép: {err}", "Couldn't copy: {err}");
        }
    }
}

/// Finish typing. Returns whether a text box was open.
fn commit_active_text_if_any(state: &mut EditorState) -> bool {
    let Some(active) = state.active_text.take() else {
        return false;
    };
    let shape = AnnotationShape::Text {
        position: active.position,
        text: active.text,
        color: active.color,
        font_size: active.font_size,
        with_backdrop: true,
    };
    let empty = matches!(&shape, AnnotationShape::Text { text, .. } if text.trim().is_empty());
    match active.editing {
        Some(index) if empty => {
            state.select(index);
            state.delete_selected();
        }
        Some(index) => {
            if state.canvas.shapes().get(index) != Some(&shape) {
                state.canvas.replace(index, shape);
                auto_sync_clipboard(state);
            }
            state.select(index);
        }
        None if empty => {}
        None => {
            state.canvas.push(shape);
            auto_sync_clipboard(state);
            state.select_newest();
        }
    }
    true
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
        let handled = handle_message(hwnd, state, msg, wparam, lparam);
        if msg != WM_TIMER && msg != WM_DESTROY {
            state.announce_status(hwnd);
        }
        handled
    });

    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

impl EditorState {
    fn anim_target(&self) -> Anim {
        // Typing instructions stay up until the text is finished.
        let visible = self.active_text.is_some()
            || self
                .status_until
                .is_some_and(|until| until > Instant::now());
        Anim::target(self.active_tool, visible, self.beautifier.enabled)
    }

    /// Show a new status message and start whatever animation the last input caused.
    fn announce_status(&mut self, hwnd: HWND) {
        if self.status_fresh || self.status_message != self.status_shown {
            self.status_fresh = false;
            self.status_shown.clone_from(&self.status_message);
            self.status_until = Some(Instant::now() + STATUS_VISIBLE);
        }
        if self.anim != self.anim_target() {
            let _ = unsafe { SetTimer(hwnd, TIMER_FRAME, FRAME_MS, None) };
        }
    }

    fn on_timer(&mut self, hwnd: HWND, id: usize) {
        let moving = self.anim.step(self.anim_target(), self.reduced_motion);
        unsafe {
            if id == TIMER_STATUS {
                let _ = KillTimer(hwnd, TIMER_STATUS);
            }
            if moving {
                let _ = SetTimer(hwnd, TIMER_FRAME, FRAME_MS, None);
            } else {
                let _ = KillTimer(hwnd, TIMER_FRAME);
                // Sleep until the message expires instead of polling.
                if let Some(left) = self
                    .status_until
                    .and_then(|until| until.checked_duration_since(Instant::now()))
                {
                    let _ = SetTimer(hwnd, TIMER_STATUS, left.as_millis() as u32 + 20, None);
                }
            }
            let _ = InvalidateRect(hwnd, None, false);
        }
    }
}

fn handle_message(
    hwnd: HWND,
    state: &mut EditorState,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    match msg {
        WM_ERASEBKGND => true,
        WM_TIMER => {
            if wparam.0 == TIMER_RESTYLE {
                state.on_restyle_timer(hwnd);
            } else {
                state.on_timer(hwnd, wparam.0);
            }
            true
        }
        WM_MOUSELEAVE => {
            state.hover = None;
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            true
        }
        WM_GETMINMAXINFO => {
            // SAFETY: For WM_GETMINMAXINFO, `lparam` points to a writable MINMAXINFO.
            let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            let work = work_area();
            info.ptMinTrackSize.x =
                (((MIN_CLIENT.0 + 16.0) * state.dpi_scale) as i32).min(work.right - work.left);
            info.ptMinTrackSize.y =
                (((MIN_CLIENT.1 + 40.0) * state.dpi_scale) as i32).min(work.bottom - work.top);
            true
        }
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
            let mut pt = windows::Win32::Foundation::POINT::default();
            if unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) }.is_ok() {
                let _ = unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt) };
                let (cx, cy) = (pt.x as f32 / state.dpi_scale, pt.y as f32 / state.dpi_scale);
                if let Some(id) = state.canvas_cursor(cx, cy) {
                    if let Ok(cursor) = unsafe { LoadCursorW(None, id) } {
                        unsafe { windows::Win32::UI::WindowsAndMessaging::SetCursor(cursor) };
                        return true;
                    }
                }
            }
            false
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            state.flush_restyle();
            let cx = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;

            if let Some(hit) = hit_toolbar(state, cx, cy) {
                if commit_active_text_if_any(state) {
                    // Picking a color right after typing is meant for that text.
                    state.pick_selected();
                }
                if hit == ToolbarHit::SizeSlider {
                    if let Some((sr, _)) = layout(state.client_w, state.client_h)
                        .into_iter()
                        .find(|(_, h)| *h == ToolbarHit::SizeSlider)
                    {
                        state.stroke_width = stroke_from_slider_x(sr, cx);
                        state.dragging_slider = true;
                        state.status_message = tf!(
                            "Độ dày nét: {}px",
                            "Stroke size: {}px",
                            state.stroke_width as u32
                        );
                        state.resize_picked(hwnd);
                        unsafe { SetCapture(hwnd) };
                    }
                } else {
                    handle_toolbar_click(hwnd, state, hit);
                }
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                return true;
            }

            let was_typing = commit_active_text_if_any(state);
            if state.press_object(hwnd, cx, cy, msg == WM_LBUTTONDBLCLK) {
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                return true;
            }
            if was_typing {
                // Clicking away only finishes the text; it does not open another one.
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
                let color = active_color(state);
                match state.active_tool {
                    ToolKind::Select => {}
                    ToolKind::Text => {
                        state.active_text = Some(ActiveTextInput {
                            position: img_pt,
                            text: String::new(),
                            color,
                            // Readable at the current zoom, so large screenshots get larger text
                            font_size: (20.0 / vp.scale).max(20.0),
                            editing: None,
                        });
                        state.status_message = tr(
                            "Đang gõ chữ. Enter để xong, Esc để hủy",
                            "Typing. Enter to finish, Esc to cancel",
                        )
                        .to_string();
                    }
                    ToolKind::StepBadge => {
                        state.canvas.push_next_step_badge(
                            img_pt,
                            color,
                            effective_badge_radius(state.stroke_width),
                        );
                        auto_sync_clipboard(state);
                        state.select_newest();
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
            }
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            true
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let step = if delta > 0 { 1.0 } else { -1.0 };
            state.stroke_width = (state.stroke_width + step).clamp(MIN_STROKE, MAX_STROKE);
            state.status_message = tf!(
                "Độ dày nét: {}px",
                "Stroke size: {}px",
                state.stroke_width as u32
            );
            state.resize_picked(hwnd);
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            true
        }
        WM_MOUSEMOVE => {
            if state.dragging_slider {
                let cx = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
                if let Some((sr, _)) = layout(state.client_w, state.client_h)
                    .into_iter()
                    .find(|(_, h)| *h == ToolbarHit::SizeSlider)
                {
                    state.stroke_width = stroke_from_slider_x(sr, cx);
                    state.status_message = tf!(
                        "Độ dày nét: {}px",
                        "Stroke size: {}px",
                        state.stroke_width as u32
                    );
                    state.resize_picked(hwnd);
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                return true;
            }
            let cx = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
            if state.drag_object(hwnd, cx, cy) {
                return true;
            }
            if !state.dragging {
                let hover = hit_toolbar(state, cx, cy);
                if hover != state.hover {
                    state.hover = hover;
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut track);
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
                return true;
            }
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
            if state.release_object(hwnd) {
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
                    | AnnotationShape::Spotlight { rect } => rect.width >= 3 && rect.height >= 3,
                    AnnotationShape::Arrow { start, end, .. } => {
                        (end.x - start.x).abs() + (end.y - start.y).abs() >= 4
                    }
                    _ => true,
                };
                if keep {
                    let needs_blur_refresh = matches!(draft, AnnotationShape::Blur { .. });
                    // Handwriting is many strokes; framing each one would get in the way.
                    let is_ink = matches!(draft, AnnotationShape::Freehand { .. });
                    state.canvas.push(draft);
                    if needs_blur_refresh {
                        refresh_display_bitmap(state);
                    }
                    auto_sync_clipboard(state);
                    if !is_ink {
                        state.select_newest();
                    }
                }
            }
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            true
        }
        WM_RBUTTONUP => {
            let cx = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
            if hit_toolbar(state, cx, cy) == Some(ToolbarHit::ToggleBg) {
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
                            state.status_message =
                                tr("Đã hủy nhập chữ", "Canceled the text").to_string();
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

            if state.is_dragging_object() {
                if vk == VK_ESCAPE.0 {
                    state.cancel_object_drag(hwnd);
                }
                return true;
            }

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
                    x if x == b'Z' as u16 => handle_toolbar_click(hwnd, state, ToolbarHit::Undo),
                    x if x == b'Y' as u16 => handle_toolbar_click(hwnd, state, ToolbarHit::Redo),
                    x if x == b'C' as u16 => handle_toolbar_click(hwnd, state, ToolbarHit::Copy),
                    x if x == b'S' as u16 => handle_toolbar_click(hwnd, state, ToolbarHit::Save),
                    _ => return false,
                }
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                return true;
            }

            match vk {
                x if x == VK_ESCAPE.0 => {
                    if state.is_picked() {
                        state.deselect();
                    } else {
                        state.flush_restyle();
                        let _ = unsafe { DestroyWindow(hwnd) };
                    }
                }
                x if x == VK_DELETE.0 || x == VK_BACK.0 => {
                    if !state.delete_selected() {
                        return false;
                    }
                }
                x if [VK_LEFT.0, VK_RIGHT.0, VK_UP.0, VK_DOWN.0].contains(&x) => {
                    let step = if is_key_down(i32::from(VK_SHIFT.0)) {
                        10
                    } else {
                        1
                    };
                    let (dx, dy) = match x {
                        x if x == VK_LEFT.0 => (-step, 0),
                        x if x == VK_RIGHT.0 => (step, 0),
                        x if x == VK_UP.0 => (0, -step),
                        _ => (0, step),
                    };
                    return state.nudge(hwnd, dx, dy);
                }
                x if x == b'V' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::Select))
                }
                x if x == b'P' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::Freehand))
                }
                x if x == b'H' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::Highlighter))
                }
                x if x == b'A' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::Arrow))
                }
                x if x == b'R' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::Rectangle))
                }
                x if x == b'T' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::Text))
                }
                x if x == b'N' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::StepBadge))
                }
                x if x == b'B' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::Blur))
                }
                x if x == b'S' as u16 => {
                    handle_toolbar_click(hwnd, state, ToolbarHit::Tool(ToolKind::Spotlight))
                }
                x if x == b'G' as u16 => {
                    state.beautifier.enabled = true;
                    state.beautifier.preset = state.beautifier.preset.next();
                    auto_sync_clipboard(state);
                }
                0xDB => {
                    // '[' key: decrease border/line thickness
                    state.stroke_width = (state.stroke_width - 1.0).max(MIN_STROKE);
                    state.status_message = tf!(
                        "Độ dày nét: {}px",
                        "Stroke size: {}px",
                        state.stroke_width as u32
                    );
                    state.resize_picked(hwnd);
                }
                0xDD => {
                    // ']' key: increase border/line thickness
                    state.stroke_width = (state.stroke_width + 1.0).min(MAX_STROKE);
                    state.status_message = tf!(
                        "Độ dày nét: {}px",
                        "Stroke size: {}px",
                        state.stroke_width as u32
                    );
                    state.resize_picked(hwnd);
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
                let _ = paint_editor(state);
                let _ = EndPaint(hwnd, &ps);
            }
            true
        }
        WM_CLOSE => {
            state.flush_restyle();
            let _ = unsafe { DestroyWindow(hwnd) };
            true
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            true
        }
        _ => false,
    }
}

fn handle_toolbar_click(hwnd: HWND, state: &mut EditorState, hit: ToolbarHit) {
    state.flush_restyle();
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
            state.deselect();
            // Smart default: switch to yellow when selecting Highlighter if currently white.
            if tool == ToolKind::Highlighter && state.active_color_idx == 5 {
                state.active_color_idx = 1;
            }
            state.status_message = match tool {
                ToolKind::Select => tr(
                    "Bấm vào hình để chọn, bấm đúp vào chữ để sửa",
                    "Click an object to select it, double-click text to edit",
                )
                .to_string(),
                ToolKind::Text => tr(
                    "Bấm vào ảnh rồi gõ chữ, Enter để xong",
                    "Click the image and type, Enter to finish",
                )
                .to_string(),
                ToolKind::Highlighter => tr(
                    "Kéo trên ảnh để tô sáng, đổi màu ở thanh dưới",
                    "Drag on the image to highlight, pick a color below",
                )
                .to_string(),
                ToolKind::StepBadge => {
                    tf!(
                        "Bấm vào ảnh để đặt số {}",
                        "Click the image to place number {}",
                        state.canvas.next_step_number()
                    )
                }
                _ => tf!(
                    "Kéo trên ảnh để dùng {}",
                    "Drag on the image to use {}",
                    tool_name(tool).0.to_lowercase()
                ),
            };
        }
        ToolbarHit::Color(idx) => {
            if idx < PALETTE_COLORS.len() {
                state.active_color_idx = idx;
                state.recolor_picked();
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
                state.status_message = tf!(
                    "Đã che {count} vùng nhạy cảm, bấm Ctrl+Z để hoàn tác",
                    "Redacted {count} sensitive areas, press Ctrl+Z to undo"
                );
            }
            Ok(_) => {
                state.status_message = tr(
                    "Không thấy email, số điện thoại, IP hay khóa API nào",
                    "No email, phone number, IP or API key found",
                )
                .to_string();
            }
            Err(e) => {
                state.status_message = tf!("Lỗi che tự động: {e}", "Couldn't redact: {e}");
            }
        },
        ToolbarHit::ScanQr => match (state.hooks.on_scan_qr)(&state.base_image) {
            Ok(codes) if !codes.is_empty() => {
                let first = &codes[0];
                let preview: String = first.chars().take(64).collect();
                state.status_message = tf!(
                    "Đã sao chép nội dung QR: {preview}",
                    "Copied QR content: {preview}"
                );
            }
            Ok(_) => {
                state.status_message = tr(
                    "Không thấy mã QR nào trong ảnh",
                    "No QR code found in the image",
                )
                .to_string();
            }
            Err(e) => {
                state.status_message = tf!("Lỗi quét QR: {e}", "Couldn't scan QR: {e}");
            }
        },
        ToolbarHit::Pin => {
            match render_final_to_pixel_buffer(state)
                .and_then(|img| (state.hooks.on_pin_image)(img))
            {
                Ok(()) => {
                    state.status_message = tr(
                        "Đã ghim ảnh. Lăn chuột để phóng to, Ctrl+lăn để làm mờ",
                        "Pinned. Scroll to zoom, Ctrl+scroll to fade",
                    )
                    .to_string();
                }
                Err(e) => {
                    state.status_message = tf!("Lỗi ghim ảnh: {e}", "Couldn't pin the image: {e}");
                }
            }
        }
        ToolbarHit::Undo => {
            state.deselect();
            if state.canvas.undo() {
                refresh_display_bitmap(state);
                auto_sync_clipboard(state);
            }
        }
        ToolbarHit::Redo => {
            state.deselect();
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
                    state.status_message = tf!("Đã lưu {name}", "Saved {name}");
                    state.status_fresh = true;
                }
                Err(err) => {
                    state.status_message =
                        tf!("Lỗi lưu file: {err}", "Couldn't save the file: {err}");
                }
            }
        }
        ToolbarHit::Settings => {
            (state.hooks.on_open_settings)();
        }
    }
}

/// Paints the Showcase backdrop, screenshot and annotations.
///
/// # Safety
/// Must be called between `BeginDraw` and `EndDraw` on `state.gfx.rt`.
unsafe fn paint_image(state: &EditorState, divider: &ID2D1SolidColorBrush) {
    let rt = &state.gfx.rt;
    let vp = compute_viewport(state);

    unsafe {
        // Showcase Background (Rounded outer corners OR transparent checkerboard) + Soft Shadow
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

            let preset = state.beautifier.preset;
            if let Ok(fill) = backdrop_brush(rt, preset, &vp.backdrop, 12.0, 1.0) {
                rt.FillRoundedRectangle(&outer_rr, &fill);
            }
            if preset.is_transparent() {
                rt.DrawRoundedRectangle(&outer_rr, divider, 1.2, None);
            }
            let rad = state
                .beautifier
                .resolved_radius(state.base_image.width(), state.base_image.height())
                * vp.scale;
            let layers = state.beautifier.shadow_layers(pad_y);
            // A failed shadow must not take the screenshot down with it.
            let _ = paint_shadow(rt, &vp.dst, rad, &layers, vp.scale, 1.0);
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
            &state.gfx.ui.dwrite,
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
            rt.DrawRectangle(&vp.dst, divider, 1.0, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_all_shapes_d2d(
    rt: &ID2D1RenderTarget,
    round_stroke: &ID2D1StrokeStyle,
    dwrite: &IDWriteFactory,
    font_subtitle: &IDWriteTextFormat,
    font_badge: &IDWriteTextFormat,
    vp: &ImageViewport,
    shapes: &[AnnotationShape],
    draft: Option<&AnnotationShape>,
    active_text: Option<&ActiveTextInput>,
) {
    // Text being rewritten is shown by the input preview below instead.
    let hidden = active_text.and_then(|t| t.editing);
    let visible = shapes
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != hidden)
        .map(|(_, shape)| shape);
    for shape in visible.chain(draft) {
        // SAFETY: Caller guarantees `rt` is inside an active `BeginDraw`/`EndDraw` block.
        unsafe {
            draw_single_shape_d2d(
                rt,
                round_stroke,
                dwrite,
                font_subtitle,
                font_badge,
                vp,
                shape,
            )
        };
    }

    if let Some(active) = active_text {
        let preview_text = format!("{}|", active.text);
        let temp = AnnotationShape::Text {
            position: active.position,
            text: preview_text,
            color: active.color,
            font_size: active.font_size,
            with_backdrop: true,
        };
        // SAFETY: Caller guarantees `rt` is inside an active `BeginDraw`/`EndDraw` block.
        unsafe {
            draw_single_shape_d2d(
                rt,
                round_stroke,
                dwrite,
                font_subtitle,
                font_badge,
                vp,
                &temp,
            )
        };
    }
}

unsafe fn draw_single_shape_d2d(
    rt: &ID2D1RenderTarget,
    round_stroke: &ID2D1StrokeStyle,
    dwrite: &IDWriteFactory,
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
                    // One path, so the translucent ink does not darken where segments meet.
                    let mapped: Vec<_> = points.iter().map(|p| map_pt(*p)).collect();
                    if let Ok(path) = stroke_path(rt, &mapped) {
                        rt.DrawGeometry(&path, &brush, w, round_stroke);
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
                if let Ok(layout) =
                    text_layout(dwrite, font_badge, &number.to_string(), r * 0.95, r * 2.0)
                {
                    let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    let _ = layout.SetMaxHeight(r * 2.0);
                    let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let origin = D2D_POINT_2F {
                        x: c.x - r,
                        y: c.y - r,
                    };
                    rt.DrawTextLayout(origin, &layout, &white, D2D1_DRAW_TEXT_OPTIONS_NONE);
                }
            }
            AnnotationShape::Text {
                position,
                text,
                color,
                font_size,
                with_backdrop,
            } => {
                let p = map_pt(*position);
                let size = *font_size * vp.scale;
                let (pad_x, pad_y) = (size * 0.4, size * 0.2);
                // Wrap at the image edge, but never into an unreadable sliver.
                let room = (vp.dst.right - p.x - pad_x * 2.0).max(size * 4.0);
                let Ok(layout) = text_layout(dwrite, font_subtitle, text, size, room) else {
                    return;
                };
                let mut m = DWRITE_TEXT_METRICS::default();
                let _ = layout.GetMetrics(&mut m);
                if *with_backdrop {
                    let backdrop = make_brush(rt, 0.06, 0.07, 0.10, 0.84);
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: p.x,
                                top: p.y,
                                right: p.x + m.widthIncludingTrailingWhitespace + pad_x * 2.0,
                                bottom: p.y + m.height + pad_y * 2.0,
                            },
                            radiusX: size * 0.3,
                            radiusY: size * 0.3,
                        },
                        &backdrop,
                    );
                }
                let fg = make_brush_rgba(rt, *color, 1.0);
                let origin = D2D_POINT_2F {
                    x: p.x + pad_x,
                    y: p.y + pad_y,
                };
                rt.DrawTextLayout(origin, &layout, &fg, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
        }
    }
}

fn stroke_path(
    rt: &ID2D1RenderTarget,
    points: &[D2D_POINT_2F],
) -> windows::core::Result<ID2D1PathGeometry> {
    // SAFETY: Standard open-figure path construction on the target's own factory.
    unsafe {
        let path = rt.GetFactory()?.CreatePathGeometry()?;
        let sink = path.Open()?;
        if let Some((first, rest)) = points.split_first() {
            sink.BeginFigure(*first, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLines(rest);
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        sink.Close()?;
        Ok(path)
    }
}

/// Lay out annotation text at an exact size so its backdrop can hug the measured result.
fn text_layout(
    dwrite: &IDWriteFactory,
    font: &IDWriteTextFormat,
    text: &str,
    size: f32,
    max_width: f32,
) -> windows::core::Result<IDWriteTextLayout> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: `wide` outlives the call, which copies the text.
    unsafe {
        let layout = dwrite.CreateTextLayout(&wide, font, max_width, 10_000.0)?;
        layout.SetFontSize(
            size,
            DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: wide.len() as u32,
            },
        )?;
        Ok(layout)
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
