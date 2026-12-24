//! Windows login startup registration via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::StartupPort;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
};

use crate::encode_wide;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "skyfSnap";

#[derive(Default)]
pub struct Win32StartupManager;

impl Win32StartupManager {
    pub fn new() -> Self {
        Self
    }
}

impl StartupPort for Win32StartupManager {
    fn is_launch_at_login_enabled(&self) -> AppResult<bool> {
        let subkey_wide = encode_wide(RUN_SUBKEY);
        let name_wide = encode_wide(VALUE_NAME);
        // SAFETY: Existence probe only; both strings are NUL-terminated and no buffers are written.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_wide.as_ptr()),
                PCWSTR(name_wide.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(true)
        } else if status == ERROR_FILE_NOT_FOUND {
            Ok(false)
        } else {
            Err(ApplicationError::ConfigIo(format!(
                "RegGetValueW(Run) failed: {status:?}"
            )))
        }
    }

    fn set_launch_at_login(&self, enabled: bool) -> AppResult<()> {
        let subkey_wide = encode_wide(RUN_SUBKEY);
        let mut hkey = HKEY::default();
        // SAFETY: Opens or creates user-scoped Windows Run key.
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_wide.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if status.is_err() {
            return Err(ApplicationError::ConfigIo(format!(
                "RegCreateKeyExW(Run) failed: {status:?}"
            )));
        }
        let _guard = RegKeyGuard(hkey);

        let name_wide = encode_wide(VALUE_NAME);
        if enabled {
            let exe = std::env::current_exe().map_err(|e| {
                ApplicationError::ConfigIo(format!("cannot resolve executable path: {e}"))
            })?;
            let cmd = format!("\"{}\" --background", exe.display());
            let val_wide = encode_wide(&cmd);
            // SAFETY: Reinterpreting UTF-16 slice as raw bytes for `REG_SZ`.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    val_wide.as_ptr().cast::<u8>(),
                    val_wide.len() * std::mem::size_of::<u16>(),
                )
            };
            let set_status =
                unsafe { RegSetValueExW(hkey, PCWSTR(name_wide.as_ptr()), 0, REG_SZ, Some(bytes)) };
            if set_status.is_err() {
                return Err(ApplicationError::ConfigIo(format!(
                    "RegSetValueExW(Run) failed: {set_status:?}"
                )));
            }
        } else {
            // Best-effort delete; missing value is not an error.
            let _ = unsafe { RegDeleteValueW(hkey, PCWSTR(name_wide.as_ptr())) };
        }

        Ok(())
    }
}

struct RegKeyGuard(HKEY);
impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Balances `RegCreateKeyExW`.
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }
}
