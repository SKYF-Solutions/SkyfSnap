//! Smart Window Detector using `EnumWindows` + `DwmGetWindowAttribute` (exact shadow-free bounds,
//! skips cloaked UWP apps on other virtual desktops and minimized/invisible windows).

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::capture::WindowDetectorPort;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::WindowInfo;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible,
};

#[derive(Default)]
pub struct Win32WindowDetector;

impl Win32WindowDetector {
    pub fn new() -> Self {
        Self
    }
}

impl WindowDetectorPort for Win32WindowDetector {
    fn list_visible_windows(&self) -> AppResult<Vec<WindowInfo>> {
        let mut results: Vec<WindowInfo> = Vec::with_capacity(64);
        let state = EnumState {
            current_pid: std::process::id(),
            results: &mut results,
        };
        let ptr = (&state as *const EnumState<'_>) as isize;
        // SAFETY: `state` lives on this stack frame for the full synchronous duration of `EnumWindows`.
        let _ = unsafe { EnumWindows(Some(enum_window_proc), LPARAM(ptr)) };
        Ok(results)
    }

    fn active_window_bounds(&self) -> AppResult<Option<Rect>> {
        // SAFETY: Queries the currently focused foreground window handle.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Ok(None);
        }
        Ok(get_exact_window_rect(hwnd))
    }
}

struct EnumState<'a> {
    current_pid: u32,
    results: &'a mut Vec<WindowInfo>,
}

unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` points to `EnumState` owned by `list_visible_windows`.
    let state = unsafe { &mut *(lparam.0 as *mut EnumState<'_>) };

    // SAFETY: Standard read-only Win32 window visibility/state queries.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }

        // Skip our own windows (tray/overlay)
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == state.current_pid {
            return BOOL(1);
        }

        // Skip cloaked UWP windows (e.g., Settings/Calculator living on another virtual desktop)
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return BOOL(1);
        }

        // Skip desktop wallpaper shell hosts
        let mut class_buf = [0u16; 64];
        let class_len = GetClassNameW(hwnd, &mut class_buf) as usize;
        if class_len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..class_len]);
            if matches!(
                class_name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Windows.UI.Core.CoreWindow"
            ) {
                return BOOL(1);
            }
        }

        let Some(bounds) = get_exact_window_rect(hwnd) else {
            return BOOL(1);
        };
        if bounds.width < 24 || bounds.height < 24 {
            return BOOL(1);
        }

        let mut title_buf = [0u16; 128];
        let title_len = GetWindowTextW(hwnd, &mut title_buf) as usize;
        let title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len])
        } else {
            String::new()
        };

        state.results.push(WindowInfo {
            id: hwnd.0 as usize as u64,
            title,
            bounds,
        });
    }

    BOOL(1)
}

fn get_exact_window_rect(hwnd: HWND) -> Option<Rect> {
    let mut rc = RECT::default();
    // SAFETY: Queries DWM shadow-free visible frame bounds, falling back to `GetWindowRect`.
    let dwm_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rc as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .is_ok();

    if !dwm_ok && unsafe { GetWindowRect(hwnd, &mut rc) }.is_err() {
        return None;
    }

    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 {
        return None;
    }
    Some(Rect::new(rc.left, rc.top, w as u32, h as u32))
}
