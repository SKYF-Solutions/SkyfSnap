//! Single-instance mutex guard and sub-millisecond Win32 `PostMessageW` action forwarding.

use std::cell::RefCell;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::{SingleInstanceOutcome, SingleInstancePort};
use skyfsnap_domain::action::AppAction;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};

use crate::encode_wide;

/// Custom Win32 message sent from secondary instances to trigger an `AppAction` on the daemon.
pub const WM_APP_TRIGGER_ACTION: u32 = WM_APP + 101;
pub const DEFAULT_WINDOW_CLASS: &str = "skyfSnap_MsgWindow";
pub const DEFAULT_MUTEX_NAME: &str = "Local\\skyfSnap.SingleInstance";

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` was created by `CreateMutexW` and is owned exclusively by this guard.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

pub struct Win32SingleInstance {
    mutex_name: String,
    window_class: String,
    guard: RefCell<Option<OwnedHandle>>,
}

impl Win32SingleInstance {
    pub fn new() -> Self {
        Self::with_names(DEFAULT_MUTEX_NAME, DEFAULT_WINDOW_CLASS)
    }

    pub fn with_names(mutex_name: impl Into<String>, window_class: impl Into<String>) -> Self {
        Self {
            mutex_name: mutex_name.into(),
            window_class: window_class.into(),
            guard: RefCell::new(None),
        }
    }

    pub fn window_class(&self) -> &str {
        &self.window_class
    }

    /// Forward an `AppAction` to an existing hidden message window identified by `window_class`.
    pub fn post_action_to_window(window_class: &str, action: AppAction) -> AppResult<bool> {
        let class_wide = encode_wide(window_class);
        // SAFETY: `class_wide` is NUL-terminated UTF-16 for the duration of `FindWindowW`.
        let hwnd =
            unsafe { FindWindowW(PCWSTR(class_wide.as_ptr()), PCWSTR::null()) }.unwrap_or_default();
        if hwnd.0.is_null() {
            return Ok(false);
        }
        // SAFETY: `hwnd` is a valid top-level window discovered via `FindWindowW`.
        unsafe {
            PostMessageW(
                hwnd,
                WM_APP_TRIGGER_ACTION,
                WPARAM(action as usize),
                LPARAM(0),
            )
        }
        .map_err(|e| ApplicationError::SingleInstance(format!("PostMessageW failed: {e}")))?;
        Ok(true)
    }
}

impl Default for Win32SingleInstance {
    fn default() -> Self {
        Self::new()
    }
}

impl SingleInstancePort for Win32SingleInstance {
    fn acquire_or_forward(&self, action: AppAction) -> AppResult<SingleInstanceOutcome> {
        let mutex_wide = encode_wide(&self.mutex_name);
        // SAFETY: `mutex_wide` is a valid NUL-terminated UTF-16 string.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(mutex_wide.as_ptr())) }
            .map_err(|e| ApplicationError::SingleInstance(format!("CreateMutexW failed: {e}")))?;
        // SAFETY: `GetLastError` immediately inspects whether `CreateMutexW` opened an existing mutex.
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;

        if already_exists {
            // Release duplicate handle right away and forward action to primary daemon.
            let _owned = OwnedHandle(handle);
            // Retry briefly in case the primary instance is still registering its message window.
            for _ in 0..10 {
                if Self::post_action_to_window(&self.window_class, action)? {
                    return Ok(SingleInstanceOutcome::ForwardedToExisting);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            return Ok(SingleInstanceOutcome::ForwardedToExisting);
        }

        *self.guard.borrow_mut() = Some(OwnedHandle(handle));
        Ok(SingleInstanceOutcome::Primary)
    }
}
