//! Layer 4 (Infrastructure - Windows 10/11): Native Win32 / COM / DXGI / Direct2D adapters.
//! All `unsafe` Win32 FFI calls are isolated in this crate behind safe RAII wrappers.

#[cfg(windows)]
pub mod alias_registry;
#[cfg(windows)]
pub mod audio_wasapi;
#[cfg(windows)]
mod backdrop_d2d;
#[cfg(windows)]
pub mod capture_dxgi;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod editor_d2d;
#[cfg(windows)]
pub mod memory;
#[cfg(windows)]
pub mod ocr_winrt;
#[cfg(windows)]
pub mod overlay_d2d;
#[cfg(windows)]
pub mod pin_window;
#[cfg(windows)]
pub mod recorder_mf;
#[cfg(windows)]
pub mod scroll_win;
#[cfg(windows)]
pub mod settings_d2d;
#[cfg(windows)]
mod settings_view;
#[cfg(windows)]
pub mod single_instance;
#[cfg(windows)]
pub mod startup_registry;
#[cfg(windows)]
pub mod toast_window;
#[cfg(windows)]
pub mod tray_hotkey;
#[cfg(windows)]
pub mod update_check;
#[cfg(windows)]
pub mod window_detect;

#[cfg(windows)]
pub(crate) fn encode_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Enable Per-Monitor DPI Awareness V2 so multi-monitor 4K/125%/150% coordinates are 1:1 physical pixels.
#[cfg(windows)]
pub fn enable_per_monitor_dpi_v2() {
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    // SAFETY: Must be called early before creating windows; failure is harmless if already set by manifest.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Whether Windows itself is displayed in Vietnamese for this user.
#[cfg(windows)]
pub fn system_language_is_vietnamese() -> bool {
    const LANG_VIETNAMESE: u16 = 0x2A;
    // SAFETY: Takes no arguments and only reads a user preference.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3FF == LANG_VIETNAMESE
}

/// Configure Windows 10/11 title bar theme (Light or Dark) and return effective monitor DPI (`96`, `120`, `144`, `192`...).
#[cfg(windows)]
pub(crate) fn configure_window_theme_and_dpi(
    hwnd: windows::Win32::Foundation::HWND,
    dark_mode: bool,
) -> f32 {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;

    let dark: i32 = i32::from(dark_mode);
    // SAFETY: Best-effort Windows 10/11 title bar theme attribute; ignored on older builds.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };

    // SAFETY: Queries monitor DPI for this specific window (returns 0 only on invalid HWND).
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        96.0
    } else {
        dpi as f32
    }
}

/// Load the embedded multi-resolution `skyfSnap.ico` (Resource ID 1) for window title bars,
/// Taskbar, Alt+Tab, and System Tray. Returns an invalid `HICON` when running in test harnesses.
#[cfg(windows)]
pub(crate) fn load_app_icon(
    hinstance: windows::Win32::Foundation::HINSTANCE,
    size_px: i32,
) -> windows::Win32::UI::WindowsAndMessaging::HICON {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        LoadImageW, HICON, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED,
    };

    let flags = if size_px <= 0 {
        LR_DEFAULTSIZE | LR_SHARED
    } else {
        LR_SHARED
    };
    let sz = size_px.max(0);
    // SAFETY: Loads embedded icon resource ID 1 (`MAKEINTRESOURCEW(1)`) from the current module.
    match unsafe {
        LoadImageW(
            hinstance,
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            sz,
            sz,
            flags,
        )
    } {
        Ok(handle) => HICON(handle.0),
        Err(_) => HICON::default(),
    }
}

/// Attach to parent console when launched from a terminal in Windows subsystem release builds
/// so `--help`, `--version`, and `--register-alias` print cleanly without popping a new window.
#[cfg(windows)]
pub fn attach_parent_console_if_present() {
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: Best-effort attach to parent terminal if one exists; failure is benign for GUI launches.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}
