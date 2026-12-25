//! Non-blocking Direct2D Floating Preview Card displayed at the bottom-right work area
//! right after capture. Shows crisp aspect-preserving thumbnail, status (`Copied ✓`),
//! one-click `Save` / `Copy` / `Close` buttons, hover-pause, and auto-dismiss after 5s.

use skyfsnap_domain::i18n::tr;
use skyfsnap_domain::tf;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::capture::PreviewToastPort;
use skyfsnap_application::ports::system::MemoryTrimmerPort;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::release::Version;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize, DROPEFFECT_COPY};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{
    SHCreateDataObject, SHDoDragDrop, SHParseDisplayName, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer,
    LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, ShowWindow,
    SystemParametersInfoW, TranslateMessage, UnregisterClassW, CS_HREDRAW, CS_VREDRAW, IDC_ARROW,
    MSG, SPI_GETWORKAREA, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CLOSE,
    WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::encode_wide;
use crate::memory::Win32MemoryTrimmer;

const TOAST_W: i32 = 324;
const TOAST_H: i32 = 242;
const MARGIN: i32 = 18;
const TIMER_AUTOCLOSE_ID: usize = 42;
const AUTOCLOSE_INITIAL_MS: u32 = 5000;
const AUTOCLOSE_AFTER_LEAVE_MS: u32 = 2500;

/// Tracks the currently visible toast HWND so a new capture replaces the previous toast cleanly.
static ACTIVE_TOAST_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Default)]
pub struct Win32PreviewToast;

impl Win32PreviewToast {
    pub fn new() -> Self {
        Self
    }
}

impl PreviewToastPort for Win32PreviewToast {
    fn show_capture_preview(
        &self,
        image: &PixelBuffer,
        copied_to_clipboard: bool,
        saved_path: Option<PathBuf>,
        on_save: Box<dyn FnOnce() -> AppResult<PathBuf> + Send + 'static>,
        on_copy: Box<dyn FnOnce() -> AppResult<()> + Send + 'static>,
    ) {
        // Close any existing preview toast before spawning the new one.
        let prev = ACTIVE_TOAST_HWND.swap(0, Ordering::SeqCst);
        if prev != 0 {
            // SAFETY: Best-effort close request to previous toast window.
            let _ = unsafe { PostMessageW(HWND(prev as *mut _), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }

        let img = image.clone();
        let _ = std::thread::Builder::new()
            .name("skyfsnap-toast".to_string())
            .spawn(move || {
                let _ = run_toast_window(img, copied_to_clipboard, saved_path, on_save, on_copy);
                Win32MemoryTrimmer::new().trim_working_set();
            });
    }
}

struct ToastGfx {
    rt: ID2D1HwndRenderTarget,
    thumb: ID2D1Bitmap,
    bg_brush: ID2D1SolidColorBrush,
    card_inner_brush: ID2D1SolidColorBrush,
    border_brush: ID2D1SolidColorBrush,
    btn_brush: ID2D1SolidColorBrush,
    btn_hover_brush: ID2D1SolidColorBrush,
    accent_brush: ID2D1SolidColorBrush,
    text_white: ID2D1SolidColorBrush,
    text_muted: ID2D1SolidColorBrush,
    text_dark: ID2D1SolidColorBrush,
    font_small: IDWriteTextFormat,
    font_btn: IDWriteTextFormat,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HoverTarget {
    None,
    Save,
    Copy,
    Close,
}

struct ToastState {
    img_w: u32,
    img_h: u32,
    status_text: String,
    saved: bool,
    saved_path: Option<PathBuf>,
    drag_arm: Option<(f32, f32)>,
    hover: HoverTarget,
    tracking_mouse: bool,
    on_save: Option<Box<dyn FnOnce() -> AppResult<PathBuf> + Send + 'static>>,
    on_copy: Option<Box<dyn FnOnce() -> AppResult<()> + Send + 'static>>,
    gfx: ToastGfx,
}

thread_local! {
    static TOAST_PTR: RefCell<Option<*mut ToastState>> = const { RefCell::new(None) };
}

fn btn_save_rect() -> D2D_RECT_F {
    D2D_RECT_F {
        left: 12.0,
        top: 198.0,
        right: 112.0,
        bottom: 228.0,
    }
}

fn btn_copy_rect() -> D2D_RECT_F {
    D2D_RECT_F {
        left: 120.0,
        top: 198.0,
        right: 220.0,
        bottom: 228.0,
    }
}

fn btn_close_rect() -> D2D_RECT_F {
    D2D_RECT_F {
        left: 228.0,
        top: 198.0,
        right: 312.0,
        bottom: 228.0,
    }
}

fn hit_test(x: f32, y: f32) -> HoverTarget {
    if in_rect(x, y, btn_save_rect()) {
        HoverTarget::Save
    } else if in_rect(x, y, btn_copy_rect()) {
        HoverTarget::Copy
    } else if in_rect(x, y, btn_close_rect()) {
        HoverTarget::Close
    } else {
        HoverTarget::None
    }
}

fn in_rect(x: f32, y: f32, r: D2D_RECT_F) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn run_toast_window(
    image: PixelBuffer,
    copied_to_clipboard: bool,
    saved_path: Option<PathBuf>,
    on_save: Box<dyn FnOnce() -> AppResult<PathBuf> + Send + 'static>,
    on_copy: Box<dyn FnOnce() -> AppResult<()> + Send + 'static>,
) -> AppResult<()> {
    let ole_ok = unsafe { OleInitialize(None) }.is_ok();
    struct OleGuard(bool);
    impl Drop for OleGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { OleUninitialize() };
            }
        }
    }
    let _ole_guard = OleGuard(ole_ok);

    let class_name = format!(
        "skyfSnap_Toast_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let class_wide = encode_wide(&class_name);
    let title_wide = encode_wide("skyfSnap Preview");

    // SAFETY: Retrieves current process HINSTANCE and default arrow cursor.
    let hmodule = unsafe { GetModuleHandleW(None) }
        .map_err(|e| skyfsnap_application::error::ApplicationError::Overlay(e.to_string()))?;
    let hinstance = HINSTANCE(hmodule.0);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(toast_wnd_proc),
        hInstance: hinstance,
        hCursor: cursor,
        lpszClassName: PCWSTR(class_wide.as_ptr()),
        ..Default::default()
    };
    // SAFETY: Registers per-toast window class; unregistered via `_class_guard`.
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Ok(());
    }
    let _class_guard = ClassGuard {
        class_wide: class_wide.clone(),
        hinstance,
    };

    // Place bottom-right of primary work area (above Taskbar).
    let mut work = RECT::default();
    // SAFETY: Queries primary monitor work area excluding Taskbar.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let x = (work.right - TOAST_W - MARGIN).max(work.left);
    let y = (work.bottom - TOAST_H - MARGIN).max(work.top);

    // SAFETY: Creates non-activating topmost floating preview card.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PCWSTR(class_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            WS_POPUP,
            x,
            y,
            TOAST_W,
            TOAST_H,
            None,
            None,
            hinstance,
            None,
        )
    }
    .map_err(|e| skyfsnap_application::error::ApplicationError::Overlay(e.to_string()))?;

    ACTIVE_TOAST_HWND.store(hwnd.0 as isize, Ordering::SeqCst);

    let gfx = create_toast_gfx(hwnd, &image)?;
    let status_text = if saved_path.is_some() {
        tf!(
            "Đã lưu và sao chép  •  {} × {}",
            "Saved & Copied  •  {} × {}",
            image.width(),
            image.height()
        )
    } else if copied_to_clipboard {
        tf!(
            "Đã sao chép  •  {} × {}",
            "Copied to Clipboard  •  {} × {}",
            image.width(),
            image.height()
        )
    } else {
        tf!(
            "Đã chụp  •  {} × {}",
            "Captured  •  {} × {}",
            image.width(),
            image.height()
        )
    };

    let mut state = ToastState {
        img_w: image.width(),
        img_h: image.height(),
        status_text,
        saved: saved_path.is_some(),
        saved_path,
        drag_arm: None,
        hover: HoverTarget::None,
        tracking_mouse: false,
        on_save: Some(on_save),
        on_copy: Some(on_copy),
        gfx,
    };

    // Drop large source PixelBuffer immediately; GPU bitmap holds the preview image now.
    drop(image);

    TOAST_PTR.with(|slot| *slot.borrow_mut() = Some(&mut state as *mut ToastState));
    let _slot_guard = SlotGuard;

    // SAFETY: Shows preview card without stealing focus from user's chat app, starts auto-close timer.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(hwnd, None, false);
        let _ = SetTimer(hwnd, TIMER_AUTOCLOSE_ID, AUTOCLOSE_INITIAL_MS, None);
    }

    let mut msg = MSG::default();
    // SAFETY: Runs toast thread message loop until dismissed or replaced.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let _ =
        ACTIVE_TOAST_HWND.compare_exchange(hwnd.0 as isize, 0, Ordering::SeqCst, Ordering::SeqCst);
    Ok(())
}

fn create_toast_gfx(hwnd: HWND, image: &PixelBuffer) -> AppResult<ToastGfx> {
    let err = |msg: String| skyfsnap_application::error::ApplicationError::Overlay(msg);
    // SAFETY: Initializes Direct2D + DirectWrite resources for the preview card.
    let factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| err(format!("D2D1CreateFactory: {e}")))?;

    let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U {
            width: TOAST_W as u32,
            height: TOAST_H as u32,
        },
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };
    let rt = unsafe { factory.CreateHwndRenderTarget(&rt_props, &hwnd_props) }
        .map_err(|e| err(format!("CreateHwndRenderTarget: {e}")))?;

    let bmp_props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let thumb = unsafe {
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
    .map_err(|e| err(format!("CreateBitmap: {e}")))?;

    let brush = |r: f32, g: f32, b: f32, a: f32| -> AppResult<ID2D1SolidColorBrush> {
        unsafe { rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None) }
            .map_err(|e| err(format!("CreateSolidColorBrush: {e}")))
    };

    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|e| err(format!("DWriteCreateFactory: {e}")))?;
    let font_small = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.0,
            w!("en-us"),
        )
    }
    .map_err(|e| err(format!("CreateTextFormat: {e}")))?;

    let font_btn = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.5,
            w!("en-us"),
        )
    }
    .map_err(|e| err(format!("CreateTextFormat btn: {e}")))?;
    // SAFETY: Centers button label text horizontally.
    let _ = unsafe { font_btn.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER) };

    let bg_brush = brush(1.0, 1.0, 1.0, 1.0)?;
    let card_inner_brush = brush(0.945, 0.957, 0.976, 1.0)?;
    let border_brush = brush(0.80, 0.85, 0.91, 1.0)?;
    let btn_brush = brush(0.92, 0.94, 0.97, 1.0)?;
    let btn_hover_brush = brush(0.86, 0.89, 0.94, 1.0)?;
    let accent_brush = brush(0.01, 0.52, 0.80, 1.0)?;
    let text_white = brush(0.08, 0.12, 0.19, 1.0)?;
    let text_muted = brush(0.38, 0.45, 0.55, 1.0)?;
    let text_dark = brush(1.0, 1.0, 1.0, 1.0)?;

    Ok(ToastGfx {
        rt,
        thumb,
        bg_brush,
        card_inner_brush,
        border_brush,
        btn_brush,
        btn_hover_brush,
        accent_brush,
        text_white,
        text_muted,
        text_dark,
        font_small,
        font_btn,
    })
}

unsafe extern "system" fn toast_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = TOAST_PTR.with(|slot| {
        let Some(ptr) = *slot.borrow() else {
            return false;
        };
        // SAFETY: `ptr` is valid while `run_toast_window` is running on this thread.
        let state = unsafe { &mut *ptr };

        match msg {
            WM_ERASEBKGND => true,
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let thumb_box = D2D_RECT_F {
                    left: 12.0,
                    top: 12.0,
                    right: (TOAST_W - 12) as f32,
                    bottom: 162.0,
                };
                if in_rect(x, y, thumb_box) {
                    state.drag_arm = Some((x, y));
                }
                true
            }
            WM_MOUSEMOVE => {
                if !state.tracking_mouse {
                    state.tracking_mouse = true;
                    // Pause auto-close while user hovers over the preview card.
                    let _ = unsafe { KillTimer(hwnd, TIMER_AUTOCLOSE_ID) };
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = unsafe { TrackMouseEvent(&mut tme) };
                }
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;

                if let Some((sx, sy)) = state.drag_arm {
                    if (x - sx).hypot(y - sy) >= 6.0 {
                        state.drag_arm = None;
                        // Ensure a real file exists on disk so native Shell Drag & Drop works
                        // directly into Zalo, Discord, Slack, Telegram, Chrome, or Desktop.
                        if state.saved_path.is_none() {
                            if let Some(save_fn) = state.on_save.take() {
                                if let Ok(path) = save_fn() {
                                    state.saved = true;
                                    state.saved_path = Some(path);
                                }
                            }
                        }
                        if let Some(ref path) = state.saved_path {
                            let _ = start_shell_file_drag(hwnd, path);
                            state.status_text = tr("Kéo thả hoàn tất ✓", "Dropped ✓").to_string();
                            let _ = unsafe { InvalidateRect(hwnd, None, false) };
                        }
                        return true;
                    }
                }

                let new_hover = hit_test(x, y);
                if new_hover != state.hover {
                    state.hover = new_hover;
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                true
            }
            WM_MOUSELEAVE => {
                state.tracking_mouse = false;
                state.drag_arm = None;
                state.hover = HoverTarget::None;
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                let _ =
                    unsafe { SetTimer(hwnd, TIMER_AUTOCLOSE_ID, AUTOCLOSE_AFTER_LEAVE_MS, None) };
                true
            }
            WM_LBUTTONUP => {
                state.drag_arm = None;
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                match hit_test(x, y) {
                    HoverTarget::Save => {
                        if let Some(save_fn) = state.on_save.take() {
                            match save_fn() {
                                Ok(path) => {
                                    state.saved = true;
                                    let name = path
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("saved")
                                        .to_string();
                                    state.saved_path = Some(path);
                                    state.status_text = tf!("Đã lưu: {name}", "Saved: {name}");
                                }
                                Err(_) => {
                                    state.status_text =
                                        tr("Chưa lưu được", "Save failed").to_string();
                                }
                            }
                            let _ = unsafe { InvalidateRect(hwnd, None, false) };
                        }
                    }
                    HoverTarget::Copy => {
                        if let Some(copy_fn) = state.on_copy.take() {
                            if copy_fn().is_ok() {
                                state.status_text = tf!(
                                    "Đã sao chép lại  •  {} × {}",
                                    "Copied again  •  {} × {}",
                                    state.img_w,
                                    state.img_h
                                );
                            }
                            let _ = unsafe { InvalidateRect(hwnd, None, false) };
                        }
                    }
                    HoverTarget::Close => {
                        let _ = unsafe { DestroyWindow(hwnd) };
                    }
                    HoverTarget::None => {}
                }
                true
            }
            WM_RBUTTONUP | WM_CLOSE => {
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_TIMER if wparam.0 == TIMER_AUTOCLOSE_ID => {
                let _ = unsafe { KillTimer(hwnd, TIMER_AUTOCLOSE_ID) };
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                    paint_toast(state);
                    let _ = EndPaint(hwnd, &ps);
                }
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
        // SAFETY: Delegates unhandled messages to default window procedure.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

unsafe fn paint_toast(state: &ToastState) {
    let rt = &state.gfx.rt;
    let full = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: TOAST_W as f32,
        bottom: TOAST_H as f32,
    };

    // Preview box area (aspect-fit centered)
    let box_rect = D2D_RECT_F {
        left: 12.0,
        top: 12.0,
        right: (TOAST_W - 12) as f32,
        bottom: 162.0,
    };
    let box_w = box_rect.right - box_rect.left;
    let box_h = box_rect.bottom - box_rect.top;
    let scale = (box_w / state.img_w.max(1) as f32).min(box_h / state.img_h.max(1) as f32);
    let draw_w = (state.img_w as f32 * scale).max(1.0);
    let draw_h = (state.img_h as f32 * scale).max(1.0);
    let dst_thumb = D2D_RECT_F {
        left: box_rect.left + (box_w - draw_w) * 0.5,
        top: box_rect.top + (box_h - draw_h) * 0.5,
        right: box_rect.left + (box_w + draw_w) * 0.5,
        bottom: box_rect.top + (box_h + draw_h) * 0.5,
    };

    unsafe {
        rt.BeginDraw();
        rt.FillRectangle(&full, &state.gfx.bg_brush);
        rt.DrawRectangle(
            &D2D_RECT_F {
                left: 1.0,
                top: 1.0,
                right: TOAST_W as f32 - 1.0,
                bottom: TOAST_H as f32 - 1.0,
            },
            &state.gfx.border_brush,
            1.5,
            None,
        );

        // Thumbnail frame + crisp aspect-preserved capture preview
        rt.FillRectangle(&box_rect, &state.gfx.card_inner_brush);
        rt.DrawBitmap(
            &state.gfx.thumb,
            Some(&dst_thumb),
            1.0,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            None,
        );

        // Status line
        draw_text(
            rt,
            &state.gfx.font_small,
            &state.gfx.text_muted,
            &state.status_text,
            D2D_RECT_F {
                left: 14.0,
                top: 170.0,
                right: (TOAST_W - 14) as f32,
                bottom: 192.0,
            },
        );

        // Action buttons: Save, Copy, Close
        let save_label = if state.saved {
            tr("Đã lưu ✓", "Saved ✓")
        } else {
            tr("Lưu", "Save")
        };
        draw_button(
            rt,
            btn_save_rect(),
            if state.saved {
                &state.gfx.btn_brush
            } else {
                &state.gfx.accent_brush
            },
            if state.saved {
                &state.gfx.text_white
            } else {
                &state.gfx.text_dark
            },
            &state.gfx.font_btn,
            save_label,
        );

        draw_button(
            rt,
            btn_copy_rect(),
            if state.hover == HoverTarget::Copy {
                &state.gfx.btn_hover_brush
            } else {
                &state.gfx.btn_brush
            },
            &state.gfx.text_white,
            &state.gfx.font_btn,
            tr("Sao chép", "Copy"),
        );

        draw_button(
            rt,
            btn_close_rect(),
            if state.hover == HoverTarget::Close {
                &state.gfx.btn_hover_brush
            } else {
                &state.gfx.btn_brush
            },
            &state.gfx.text_white,
            &state.gfx.font_btn,
            tr("Đóng", "Close"),
        );

        let _ = rt.EndDraw(None, None);
    }
}

unsafe fn draw_button(
    rt: &ID2D1HwndRenderTarget,
    rect: D2D_RECT_F,
    bg: &ID2D1SolidColorBrush,
    fg: &ID2D1SolidColorBrush,
    font: &IDWriteTextFormat,
    label: &str,
) {
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: 5.0,
        radiusY: 5.0,
    };
    unsafe {
        rt.FillRoundedRectangle(&rounded, bg);
        draw_text(
            rt,
            font,
            fg,
            label,
            D2D_RECT_F {
                left: rect.left,
                top: rect.top + 6.0,
                right: rect.right,
                bottom: rect.bottom,
            },
        );
    }
}

unsafe fn draw_text(
    rt: &ID2D1HwndRenderTarget,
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
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

struct SlotGuard;
impl Drop for SlotGuard {
    fn drop(&mut self) {
        TOAST_PTR.with(|slot| *slot.borrow_mut() = None);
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

/// Initiates a genuine Windows Shell drag-and-drop operation for `path` so the user can drag
/// the preview thumbnail directly into Zalo, Discord, Slack, Telegram, Chrome, or Desktop.
fn start_shell_file_drag(hwnd: HWND, path: &std::path::Path) -> AppResult<()> {
    let wide = encode_wide(&path.to_string_lossy());
    let mut pidl = std::ptr::null_mut();
    // SAFETY: Parses filesystem path into an item ID list freed below via `CoTaskMemFree`.
    unsafe { SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut pidl, 0, None) }
        .map_err(|e| skyfsnap_application::error::ApplicationError::Overlay(e.to_string()))?;

    struct PidlGuard(*mut windows::Win32::UI::Shell::Common::ITEMIDLIST);
    impl Drop for PidlGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CoTaskMemFree(Some(self.0.cast())) };
            }
        }
    }
    let _pidl_guard = PidlGuard(pidl);

    let items = [pidl as *const _];
    // SAFETY: Builds Shell `IDataObject` representing the file and runs modal `SHDoDragDrop`.
    let data_obj: IDataObject = unsafe { SHCreateDataObject(None, Some(&items), None) }
        .map_err(|e| skyfsnap_application::error::ApplicationError::Overlay(e.to_string()))?;

    let _ = unsafe { SHDoDragDrop(hwnd, &data_obj, None, DROPEFFECT_COPY) };
    Ok(())
}

/// Shows a lightweight non-blocking Light-Mode status notification toast at the bottom-right
/// work area (used after Video/GIF recording, OCR copy, QR scan, or error reporting).
pub fn show_status_toast(title: &str, detail: &str, reveal_file: Option<PathBuf>) {
    spawn_status_toast(title, detail, reveal_file.map(ToastLink::Folder));
}

/// Tells the user about a newer version, with a button that opens its download page.
pub fn show_update_toast(version: Version) {
    spawn_status_toast(
        &tf!(
            "Đã có SkyfSnap {version}",
            "SkyfSnap {version} is available"
        ),
        &tf!(
            "Bạn đang dùng bản {}. Bấm để mở trang tải.",
            "You have version {}. Open the download page to update.",
            Version::current()
        ),
        Some(ToastLink::Release(version)),
    );
}

enum ToastLink {
    /// Show this file in its folder.
    Folder(PathBuf),
    Release(Version),
}

fn spawn_status_toast(title: &str, detail: &str, link: Option<ToastLink>) {
    let title = title.to_string();
    let detail = detail.to_string();
    let _ = std::thread::Builder::new()
        .name("skyfsnap-status-toast".to_string())
        .spawn(move || {
            let _ = run_status_toast_window(title, detail, link);
            Win32MemoryTrimmer::new().trim_working_set();
        });
}

struct StatusToastState {
    title: String,
    detail: String,
    link: Option<ToastLink>,
    rt: ID2D1HwndRenderTarget,
    font_title: IDWriteTextFormat,
    font_detail: IDWriteTextFormat,
    font_btn: IDWriteTextFormat,
    bg_brush: ID2D1SolidColorBrush,
    border_brush: ID2D1SolidColorBrush,
    accent_brush: ID2D1SolidColorBrush,
    btn_brush: ID2D1SolidColorBrush,
    text_primary: ID2D1SolidColorBrush,
    text_muted: ID2D1SolidColorBrush,
    text_white: ID2D1SolidColorBrush,
}

thread_local! {
    static STATUS_TOAST_PTR: RefCell<Option<*mut StatusToastState>> = const { RefCell::new(None) };
}

const STATUS_W: i32 = 388;
const STATUS_H: i32 = 114;

fn run_status_toast_window(
    title: String,
    detail: String,
    link: Option<ToastLink>,
) -> AppResult<()> {
    let ole_ok = unsafe { OleInitialize(None) }.is_ok();
    struct OleGuard(bool);
    impl Drop for OleGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { OleUninitialize() };
            }
        }
    }
    let _ole_guard = OleGuard(ole_ok);

    let class_name = format!(
        "skyfSnap_StatusToast_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let class_wide = encode_wide(&class_name);
    let title_wide = encode_wide("skyfSnap Notification");

    let hmodule = unsafe { GetModuleHandleW(None) }
        .map_err(|e| skyfsnap_application::error::ApplicationError::Overlay(e.to_string()))?;
    let hinstance = HINSTANCE(hmodule.0);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(status_toast_wnd_proc),
        hInstance: hinstance,
        hCursor: cursor,
        lpszClassName: PCWSTR(class_wide.as_ptr()),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Ok(());
    }
    let _class_guard = ClassGuard {
        class_wide: class_wide.clone(),
        hinstance,
    };

    let mut work = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let x = (work.right - STATUS_W - MARGIN).max(work.left);
    let y = (work.bottom - STATUS_H - MARGIN).max(work.top);

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PCWSTR(class_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            WS_POPUP,
            x,
            y,
            STATUS_W,
            STATUS_H,
            None,
            None,
            hinstance,
            None,
        )
    }
    .map_err(|e| skyfsnap_application::error::ApplicationError::Overlay(e.to_string()))?;

    let err = |msg: String| skyfsnap_application::error::ApplicationError::Overlay(msg);
    let factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| err(format!("D2D1CreateFactory: {e}")))?;
    let rt = unsafe {
        factory.CreateHwndRenderTarget(
            &D2D1_RENDER_TARGET_PROPERTIES {
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            },
            &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: STATUS_W as u32,
                    height: STATUS_H as u32,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            },
        )
    }
    .map_err(|e| err(format!("CreateHwndRenderTarget: {e}")))?;

    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|e| err(format!("DWriteCreateFactory: {e}")))?;
    let font_title = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            13.5,
            w!("vi-vn"),
        )
    }
    .map_err(|e| err(e.to_string()))?;
    let font_detail = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            11.5,
            w!("vi-vn"),
        )
    }
    .map_err(|e| err(e.to_string()))?;
    let font_btn = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.0,
            w!("vi-vn"),
        )
    }
    .map_err(|e| err(e.to_string()))?;
    let _ = unsafe { font_btn.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER) };

    let mk = |r: f32, g: f32, b: f32| -> AppResult<ID2D1SolidColorBrush> {
        unsafe { rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a: 1.0 }, None) }
            .map_err(|e| err(e.to_string()))
    };

    let visible_ms = match link {
        Some(ToastLink::Release(_)) => 15_000,
        _ => 6000,
    };
    let mut state = StatusToastState {
        title,
        detail,
        link,
        bg_brush: mk(1.0, 1.0, 1.0)?,
        border_brush: mk(0.80, 0.85, 0.91)?,
        accent_brush: mk(0.01, 0.52, 0.80)?,
        btn_brush: mk(0.92, 0.94, 0.97)?,
        text_primary: mk(0.08, 0.12, 0.19)?,
        text_muted: mk(0.38, 0.45, 0.55)?,
        text_white: mk(1.0, 1.0, 1.0)?,
        rt,
        font_title,
        font_detail,
        font_btn,
    };

    STATUS_TOAST_PTR.with(|slot| *slot.borrow_mut() = Some(&mut state as *mut StatusToastState));
    struct StatusSlotGuard;
    impl Drop for StatusSlotGuard {
        fn drop(&mut self) {
            STATUS_TOAST_PTR.with(|slot| *slot.borrow_mut() = None);
        }
    }
    let _slot_guard = StatusSlotGuard;

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(hwnd, None, false);
        let _ = SetTimer(hwnd, TIMER_AUTOCLOSE_ID, visible_ms, None);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

unsafe extern "system" fn status_toast_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = STATUS_TOAST_PTR.with(|slot| {
        let Some(ptr) = *slot.borrow() else {
            return false;
        };
        let state = unsafe { &mut *ptr };
        match msg {
            WM_ERASEBKGND => true,
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let open_r = D2D_RECT_F {
                    left: 14.0,
                    top: 72.0,
                    right: 158.0,
                    bottom: 100.0,
                };
                if in_rect(x, y, open_r) {
                    match &state.link {
                        Some(ToastLink::Folder(p)) => {
                            let args = format!("/select,\"{}\"", p.display());
                            let open_w = encode_wide("open");
                            let exp_w = encode_wide("explorer.exe");
                            let args_w = encode_wide(&args);
                            unsafe {
                                ShellExecuteW(
                                    hwnd,
                                    PCWSTR(open_w.as_ptr()),
                                    PCWSTR(exp_w.as_ptr()),
                                    PCWSTR(args_w.as_ptr()),
                                    PCWSTR::null(),
                                    windows::Win32::UI::WindowsAndMessaging::SW_SHOW,
                                );
                            }
                        }
                        Some(ToastLink::Release(version)) => {
                            crate::update_check::open_web_page(&version.page());
                        }
                        None => {}
                    }
                }
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_RBUTTONUP | WM_CLOSE => {
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_TIMER if wparam.0 == TIMER_AUTOCLOSE_ID => {
                let _ = unsafe { KillTimer(hwnd, TIMER_AUTOCLOSE_ID) };
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                    let rt = &state.rt;
                    rt.BeginDraw();
                    rt.FillRectangle(
                        &D2D_RECT_F {
                            left: 0.0,
                            top: 0.0,
                            right: STATUS_W as f32,
                            bottom: STATUS_H as f32,
                        },
                        &state.bg_brush,
                    );
                    rt.DrawRectangle(
                        &D2D_RECT_F {
                            left: 1.0,
                            top: 1.0,
                            right: STATUS_W as f32 - 1.0,
                            bottom: STATUS_H as f32 - 1.0,
                        },
                        &state.border_brush,
                        1.5,
                        None,
                    );
                    draw_text(
                        rt,
                        &state.font_title,
                        &state.text_primary,
                        &state.title,
                        D2D_RECT_F {
                            left: 14.0,
                            top: 12.0,
                            right: STATUS_W as f32 - 14.0,
                            bottom: 36.0,
                        },
                    );
                    draw_text(
                        rt,
                        &state.font_detail,
                        &state.text_muted,
                        &state.detail,
                        D2D_RECT_F {
                            left: 14.0,
                            top: 38.0,
                            right: STATUS_W as f32 - 14.0,
                            bottom: 66.0,
                        },
                    );
                    if state.link.is_some() {
                        draw_button(
                            rt,
                            D2D_RECT_F {
                                left: 14.0,
                                top: 72.0,
                                right: 158.0,
                                bottom: 100.0,
                            },
                            &state.accent_brush,
                            &state.text_white,
                            &state.font_btn,
                            match state.link {
                                Some(ToastLink::Release(_)) => tr("Tải bản mới", "Get it"),
                                _ => tr("Mở thư mục", "Open folder"),
                            },
                        );
                    }
                    draw_button(
                        rt,
                        D2D_RECT_F {
                            left: STATUS_W as f32 - 102.0,
                            top: 72.0,
                            right: STATUS_W as f32 - 14.0,
                            bottom: 100.0,
                        },
                        &state.btn_brush,
                        &state.text_primary,
                        &state.font_btn,
                        tr("Đóng", "Close"),
                    );
                    let _ = rt.EndDraw(None, None);
                    let _ = EndPaint(hwnd, &ps);
                }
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
