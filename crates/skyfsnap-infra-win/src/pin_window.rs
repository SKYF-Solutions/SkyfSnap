//! Native Windows Always-on-Top Pinned Screenshot Window (`Win32PinWindow`) with Ghost Mode.
//!
//! Features:
//! - Borderless Direct2D floating window pinned above all other apps (`WS_EX_TOPMOST`).
//! - Drag anywhere to move.
//! - Scroll wheel to zoom (`20%`–`500%`), `Ctrl + Scroll` to adjust opacity (`15%`–`100%`).
//! - Press `G` to toggle **Ghost Click-Through Mode** (`WS_EX_TRANSPARENT` + semi-transparent + cyan border)
//!   so clicks pass right through into your IDE/Browser underneath. Hold `Alt` while in Ghost Mode to
//!   temporarily grab, move, un-ghost (`G`), or close (`Esc` / Double-Click / Right-Click).
//! - Press `Ctrl+C` to copy the pinned image back to clipboard.

use std::cell::RefCell;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::ClipboardPort;
use skyfsnap_application::ports::system::MemoryTrimmerPort;
use skyfsnap_application::ports::utilities::PinWindowPort;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::pin::PinnedWindowState;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_ESCAPE, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TranslateMessage, UnregisterClassW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW,
    GWL_EXSTYLE, HWND_TOPMOST, IDC_SIZEALL, LWA_ALPHA, MSG, SPI_GETWORKAREA, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::clipboard::Win32ClipboardAdapter;
use crate::encode_wide;
use crate::memory::Win32MemoryTrimmer;

const GHOST_PEEK_TIMER_ID: usize = 91;

#[derive(Default)]
pub struct Win32PinWindow;

impl Win32PinWindow {
    pub fn new() -> Self {
        Self
    }
}

impl PinWindowPort for Win32PinWindow {
    fn spawn_pin_window(&self, image: PixelBuffer) -> AppResult<()> {
        let _ = std::thread::Builder::new()
            .name("skyfsnap-pin".to_string())
            .spawn(move || {
                let _ = run_pin_window(image);
                Win32MemoryTrimmer::new().trim_working_set();
            })
            .map_err(|e| ApplicationError::Overlay(format!("spawn pin window: {e}")))?;
        Ok(())
    }
}

struct PinState {
    image: PixelBuffer,
    pin: PinnedWindowState,
    dragging: bool,
    drag_offset_x: i32,
    drag_offset_y: i32,
    temp_unghosted_by_alt: bool,
    rt: ID2D1HwndRenderTarget,
    bitmap: ID2D1Bitmap,
    border_normal: ID2D1SolidColorBrush,
    border_ghost: ID2D1SolidColorBrush,
}

thread_local! {
    static PIN_PTR: RefCell<Option<*mut PinState>> = const { RefCell::new(None) };
}

fn run_pin_window(image: PixelBuffer) -> AppResult<()> {
    let class_name = format!(
        "skyfSnap_Pin_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let class_wide = encode_wide(&class_name);
    let title_wide = encode_wide("skyfSnap Pin (Wheel: Zoom • Ctrl+Wheel: Opacity • G: Ghost)");

    let hmodule = unsafe { GetModuleHandleW(None) }
        .map_err(|e| ApplicationError::Overlay(format!("GetModuleHandleW: {e}")))?;
    let hinstance = HINSTANCE(hmodule.0);
    let cursor = unsafe { LoadCursorW(None, IDC_SIZEALL) }.unwrap_or_default();

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(pin_wnd_proc),
        hInstance: hinstance,
        hCursor: cursor,
        lpszClassName: PCWSTR(class_wide.as_ptr()),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(ApplicationError::Overlay(
            "RegisterClassW pin failed".to_string(),
        ));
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
    let work_w = (work.right - work.left).max(400) as u32;
    let work_h = (work.bottom - work.top).max(300) as u32;

    // Fit oversized captures nicely within 70% of the work area initially.
    let mut pin = PinnedWindowState::default();
    let max_init_w = (work_w as f32) * 0.70;
    let max_init_h = (work_h as f32) * 0.70;
    if image.width() as f32 > max_init_w || image.height() as f32 > max_init_h {
        pin.zoom = (max_init_w / image.width().max(1) as f32)
            .min(max_init_h / image.height().max(1) as f32)
            .clamp(PinnedWindowState::MIN_ZOOM, 1.0);
    }
    let (init_w, init_h) = pin.scaled_dimensions(image.width(), image.height());
    let x = work.left + ((work.right - work.left) - init_w as i32) / 2;
    let y = work.top + ((work.bottom - work.top) - init_h as i32) / 2;

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            PCWSTR(class_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            WS_POPUP,
            x,
            y,
            init_w as i32,
            init_h as i32,
            None,
            None,
            hinstance,
            None,
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateWindowExW pin: {e}")))?;

    let _ = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), pin.alpha_byte(), LWA_ALPHA) };

    let err = |msg: String| ApplicationError::Overlay(msg);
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
                    width: init_w,
                    height: init_h,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            },
        )
    }
    .map_err(|e| err(format!("CreateHwndRenderTarget pin: {e}")))?;

    // Premultiply alpha for crisp rounded transparent screenshots when pinned.
    let mut premul = image.bgra_bytes().to_vec();
    for px in premul.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        if a < 255 {
            px[0] = ((u16::from(px[0]) * a + 127) / 255) as u8;
            px[1] = ((u16::from(px[1]) * a + 127) / 255) as u8;
            px[2] = ((u16::from(px[2]) * a + 127) / 255) as u8;
        }
    }
    let bitmap = unsafe {
        rt.CreateBitmap(
            D2D_SIZE_U {
                width: image.width(),
                height: image.height(),
            },
            Some(premul.as_ptr().cast()),
            image.stride(),
            &D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            },
        )
    }
    .map_err(|e| err(format!("CreateBitmap pin: {e}")))?;

    let border_normal = unsafe {
        rt.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 0.01,
                g: 0.52,
                b: 0.80,
                a: 0.85,
            },
            None,
        )
    }
    .map_err(|e| err(e.to_string()))?;

    let border_ghost = unsafe {
        rt.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 0.06,
                g: 0.85,
                b: 0.72,
                a: 0.95,
            },
            None,
        )
    }
    .map_err(|e| err(e.to_string()))?;

    let mut state = PinState {
        image,
        pin,
        dragging: false,
        drag_offset_x: 0,
        drag_offset_y: 0,
        temp_unghosted_by_alt: false,
        rt,
        bitmap,
        border_normal,
        border_ghost,
    };

    PIN_PTR.with(|slot| *slot.borrow_mut() = Some(&mut state as *mut PinState));
    struct SlotGuard;
    impl Drop for SlotGuard {
        fn drop(&mut self) {
            PIN_PTR.with(|slot| *slot.borrow_mut() = None);
        }
    }
    let _slot_guard = SlotGuard;

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(hwnd, None, false);
        // Lightweight timer checks if user holds Alt to temporarily grab a Ghost-Mode pin.
        let _ = SetTimer(hwnd, GHOST_PEEK_TIMER_ID, 120, None);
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

unsafe fn set_click_through(hwnd: HWND, enabled: bool) {
    let cur = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let flag = WS_EX_TRANSPARENT.0 as isize;
    let next = if enabled { cur | flag } else { cur & !flag };
    if next != cur {
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

unsafe extern "system" fn pin_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = PIN_PTR.with(|slot| {
        let Some(ptr) = *slot.borrow() else {
            return false;
        };
        let state = unsafe { &mut *ptr };

        match msg {
            WM_ERASEBKGND => true,
            WM_TIMER if wparam.0 == GHOST_PEEK_TIMER_ID => {
                if state.pin.ghost_click_through {
                    let alt_down =
                        (unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) } & (1 << 15)) != 0;
                    if alt_down && !state.temp_unghosted_by_alt {
                        state.temp_unghosted_by_alt = true;
                        unsafe { set_click_through(hwnd, false) };
                    } else if !alt_down && state.temp_unghosted_by_alt && !state.dragging {
                        state.temp_unghosted_by_alt = false;
                        unsafe { set_click_through(hwnd, true) };
                    }
                }
                true
            }
            WM_LBUTTONDOWN => {
                let mut cur = POINT::default();
                let mut wr = RECT::default();
                unsafe {
                    let _ = GetCursorPos(&mut cur);
                    let _ = GetWindowRect(hwnd, &mut wr);
                    SetCapture(hwnd);
                }
                state.dragging = true;
                state.drag_offset_x = cur.x - wr.left;
                state.drag_offset_y = cur.y - wr.top;
                true
            }
            WM_MOUSEMOVE => {
                if state.dragging {
                    let mut cur = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut cur);
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            cur.x - state.drag_offset_x,
                            cur.y - state.drag_offset_y,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER,
                        );
                    }
                }
                true
            }
            WM_LBUTTONUP => {
                if state.dragging {
                    state.dragging = false;
                    let _ = unsafe { ReleaseCapture() };
                }
                true
            }
            WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_CLOSE => {
                let _ = unsafe { KillTimer(hwnd, GHOST_PEEK_TIMER_ID) };
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as i32;
                let steps = if delta > 0 { 1 } else { -1 };
                let ctrl = (unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } as u16 & 0x8000) != 0;

                if ctrl {
                    state.pin.adjust_opacity(steps as f32 * 0.08);
                    let _ = unsafe {
                        SetLayeredWindowAttributes(
                            hwnd,
                            COLORREF(0),
                            state.pin.alpha_byte(),
                            LWA_ALPHA,
                        )
                    };
                } else {
                    state.pin.zoom_by_steps(steps);
                    let (nw, nh) = state
                        .pin
                        .scaled_dimensions(state.image.width(), state.image.height());
                    let mut wr = RECT::default();
                    unsafe {
                        let _ = GetWindowRect(hwnd, &mut wr);
                        let cx = (wr.left + wr.right) / 2;
                        let cy = (wr.top + wr.bottom) / 2;
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            cx - (nw as i32) / 2,
                            cy - (nh as i32) / 2,
                            nw as i32,
                            nh as i32,
                            SWP_NOZORDER,
                        );
                        let _ = state.rt.Resize(&D2D_SIZE_U {
                            width: nw,
                            height: nh,
                        });
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
                true
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                let ctrl = (unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } as u16 & 0x8000) != 0;
                if vk == VK_ESCAPE.0 {
                    let _ = unsafe { KillTimer(hwnd, GHOST_PEEK_TIMER_ID) };
                    let _ = unsafe { DestroyWindow(hwnd) };
                    return true;
                }
                if vk == b'G' as u16 {
                    let ghost = state.pin.toggle_ghost();
                    state.temp_unghosted_by_alt = false;
                    unsafe {
                        let _ = SetLayeredWindowAttributes(
                            hwnd,
                            COLORREF(0),
                            state.pin.alpha_byte(),
                            LWA_ALPHA,
                        );
                        set_click_through(hwnd, ghost);
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                    return true;
                }
                if ctrl && vk == b'C' as u16 {
                    let _ = Win32ClipboardAdapter::new().write_image(&state.image, None);
                    return true;
                }
                false
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let (w, h) = state
                    .pin
                    .scaled_dimensions(state.image.width(), state.image.height());
                let full = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: w as f32,
                    bottom: h as f32,
                };
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                    state.rt.BeginDraw();
                    state.rt.Clear(Some(&D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    }));
                    state.rt.DrawBitmap(
                        &state.bitmap,
                        Some(&full),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                    let border = if state.pin.ghost_click_through {
                        &state.border_ghost
                    } else {
                        &state.border_normal
                    };
                    state.rt.DrawRectangle(
                        &D2D_RECT_F {
                            left: 1.0,
                            top: 1.0,
                            right: w as f32 - 1.0,
                            bottom: h as f32 - 1.0,
                        },
                        border,
                        2.0,
                        None,
                    );
                    let _ = state.rt.EndDraw(None, None);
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

struct ClassGuard {
    class_wide: Vec<u16>,
    hinstance: HINSTANCE,
}
impl Drop for ClassGuard {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterClassW(PCWSTR(self.class_wide.as_ptr()), self.hinstance) };
    }
}
