//! Native Windows quick-launch alias (`ss`) registration:
//! 1. HKCU App Paths (`ss.exe` -> `skyfSnap.exe`) so `Win + R` -> `ss` launches instantly.
//! 2. Start Menu shortcut (`skyfSnap.lnk`) via COM `IShellLinkW` with `ss` search keywords.

use std::path::{Path, PathBuf};

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::AliasRegistryPort;
use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

use crate::encode_wide;

const APP_PATHS_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths\ss.exe";

#[derive(Default)]
pub struct Win32AliasRegistry;

impl Win32AliasRegistry {
    pub fn new() -> Self {
        Self
    }

    pub fn shortcut_path() -> AppResult<PathBuf> {
        let appdata = std::env::var("APPDATA").map_err(|_| {
            ApplicationError::AliasRegistry("APPDATA environment variable not set".to_string())
        })?;
        Ok(PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("skyfSnap.lnk"))
    }
}

impl AliasRegistryPort for Win32AliasRegistry {
    fn register_alias(&self) -> AppResult<String> {
        let exe_path = std::env::current_exe().map_err(|e| {
            ApplicationError::AliasRegistry(format!("cannot resolve current executable: {e}"))
        })?;
        let exe_str = exe_path.to_string_lossy().into_owned();
        let exe_dir = exe_path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        write_app_paths_key(&exe_str, &exe_dir)?;

        let lnk_path = Self::shortcut_path()?;
        create_start_menu_shortcut(&exe_path, &lnk_path)?;

        Ok(format!(
            "Registered 'ss' alias:\n  - Win+R App Path: HKCU\\{APP_PATHS_SUBKEY} -> {exe_str}\n  - Start Menu: {}",
            lnk_path.display()
        ))
    }

    fn unregister_alias(&self) -> AppResult<String> {
        let subkey_wide = encode_wide(APP_PATHS_SUBKEY);
        // SAFETY: Removes only the user-scoped `ss.exe` App Paths subkey if present.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(subkey_wide.as_ptr())) };

        if let Ok(lnk_path) = Self::shortcut_path() {
            let _ = std::fs::remove_file(lnk_path);
        }

        Ok("Unregistered 'ss' alias and Start Menu shortcut.".to_string())
    }
}

fn write_app_paths_key(exe_path: &str, exe_dir: &str) -> AppResult<()> {
    let subkey_wide = encode_wide(APP_PATHS_SUBKEY);
    let mut hkey = HKEY::default();
    // SAFETY: Creates/opens user-scoped App Paths key for `ss.exe`.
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
        return Err(ApplicationError::AliasRegistry(format!(
            "RegCreateKeyExW failed: {:?}",
            status
        )));
    }
    let _guard = RegKeyGuard(hkey);

    set_reg_sz(hkey, None, exe_path)?;
    set_reg_sz(hkey, Some("Path"), exe_dir)?;
    Ok(())
}

fn set_reg_sz(hkey: HKEY, name: Option<&str>, value: &str) -> AppResult<()> {
    let name_wide = name.map(encode_wide);
    let name_ptr = name_wide
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    let value_wide = encode_wide(value);
    // SAFETY: Reinterpreting UTF-16 slice as raw bytes matching `REG_SZ` specification.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            value_wide.as_ptr().cast::<u8>(),
            value_wide.len() * std::mem::size_of::<u16>(),
        )
    };
    // SAFETY: `hkey` is open with `KEY_WRITE` and `bytes` is NUL-terminated UTF-16.
    let status = unsafe { RegSetValueExW(hkey, name_ptr, 0, REG_SZ, Some(bytes)) };
    if status.is_err() {
        return Err(ApplicationError::AliasRegistry(format!(
            "RegSetValueExW failed: {:?}",
            status
        )));
    }
    Ok(())
}

fn create_start_menu_shortcut(target_exe: &Path, shortcut_path: &Path) -> AppResult<()> {
    if let Some(parent) = shortcut_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ApplicationError::AliasRegistry(format!("failed to create Start Menu dir: {e}"))
        })?;
    }

    // SAFETY: Initializes COM STA for this call and balances with `CoUninitialize` via RAII guard.
    let com_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _com_guard = com_hr.is_ok().then_some(ComGuard);

    // SAFETY: Creates standard Windows `ShellLink` COM object.
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| {
            ApplicationError::AliasRegistry(format!("CoCreateInstance(ShellLink): {e}"))
        })?;

    let target_wide = encode_wide(&target_exe.to_string_lossy());
    let desc_wide = encode_wide("ss — skyfSnap fast screenshot & screen recorder");
    let workdir_wide = target_exe
        .parent()
        .map(|p| encode_wide(&p.to_string_lossy()))
        .unwrap_or_else(|| encode_wide(""));

    // SAFETY: Passing valid NUL-terminated UTF-16 strings to `IShellLinkW`.
    unsafe {
        link.SetPath(PCWSTR(target_wide.as_ptr()))
            .map_err(|e| ApplicationError::AliasRegistry(format!("SetPath failed: {e}")))?;
        link.SetDescription(PCWSTR(desc_wide.as_ptr()))
            .map_err(|e| ApplicationError::AliasRegistry(format!("SetDescription failed: {e}")))?;
        link.SetWorkingDirectory(PCWSTR(workdir_wide.as_ptr()))
            .map_err(|e| {
                ApplicationError::AliasRegistry(format!("SetWorkingDirectory failed: {e}"))
            })?;
    }

    let persist: IPersistFile = link
        .cast()
        .map_err(|e| ApplicationError::AliasRegistry(format!("QI IPersistFile failed: {e}")))?;
    let lnk_wide = encode_wide(&shortcut_path.to_string_lossy());
    // SAFETY: Saves the `.lnk` file to the user's Start Menu Programs directory.
    unsafe { persist.Save(PCWSTR(lnk_wide.as_ptr()), true) }
        .map_err(|e| ApplicationError::AliasRegistry(format!("IPersistFile::Save failed: {e}")))?;

    Ok(())
}

struct RegKeyGuard(HKEY);
impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Closes registry handle opened by `RegCreateKeyExW`.
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: Balances a successful `CoInitializeEx` on the same thread.
        unsafe { CoUninitialize() };
    }
}
