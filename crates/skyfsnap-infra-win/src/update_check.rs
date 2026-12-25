//! Asks GitHub for the newest release. Only looks: downloading is left to the user's browser.

use std::sync::Mutex;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_domain::release::{Version, LATEST_RELEASE_PATH};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_LOCATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::encode_wide;

static NEWER: Mutex<Option<Version>> = Mutex::new(None);

/// The newer release found by the last check, if any.
pub fn known_update() -> Option<Version> {
    *NEWER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Look up the newest release. Blocks for as long as the network needs, so not for a UI thread.
pub fn check_for_update() -> AppResult<Option<Version>> {
    let url = latest_release_url()
        .map_err(|e| ApplicationError::Unsupported(format!("GitHub: {}", e.message())))?;
    let latest = Version::from_release_url(&url)
        .ok_or_else(|| ApplicationError::Unsupported("GitHub: unexpected answer".to_string()))?;
    let newer = (latest > Version::current()).then_some(latest);
    *NEWER.lock().unwrap_or_else(|e| e.into_inner()) = newer;
    Ok(newer)
}

pub fn open_web_page(url: &str) {
    let url = encode_wide(url);
    // SAFETY: Both strings are NUL-terminated and outlive the call.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(url.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(raw: *mut core::ffi::c_void) -> windows::core::Result<Self> {
        if raw.is_null() {
            return Err(windows::core::Error::from_win32());
        }
        Ok(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: Owned WinHTTP handle, closed once.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// GitHub answers `releases/latest` with a redirect that names the version, so there is no page to
/// download and nothing to parse.
fn latest_release_url() -> windows::core::Result<String> {
    let path = encode_wide(LATEST_RELEASE_PATH);
    // SAFETY: Handles are checked and closed by `Handle`; strings and buffers outlive the calls.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("SkyfSnap"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 10_000)?;
        let server = Handle::new(WinHttpConnect(
            session.0,
            w!("github.com"),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            w!("HEAD"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()),
        )?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let mut text = [0u16; 512];
        let mut bytes = std::mem::size_of_val(&text) as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            Some(text.as_mut_ptr().cast()),
            &mut bytes,
            std::ptr::null_mut(),
        )?;
        Ok(PWSTR(text.as_mut_ptr()).to_string().unwrap_or_default())
    }
}
