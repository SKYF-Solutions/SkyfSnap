//! macOS quick-launch `ss` CLI symlink registration (`~/.local/bin/ss`).
//! Spotlight `ss` matching is handled via `CFBundleDisplayName = skyfSnap` & `MDItemKeywords` in Info.plist.

use std::os::unix::fs::symlink;
use std::path::PathBuf;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::AliasRegistryPort;

#[derive(Default)]
pub struct MacOsAliasRegistry;

impl MacOsAliasRegistry {
    pub fn new() -> Self {
        Self
    }

    fn symlink_path() -> AppResult<PathBuf> {
        let home = std::env::var("HOME").map_err(|_| {
            ApplicationError::AliasRegistry("HOME environment variable not set".to_string())
        })?;
        Ok(PathBuf::from(home).join(".local").join("bin").join("ss"))
    }
}

impl AliasRegistryPort for MacOsAliasRegistry {
    fn register_alias(&self) -> AppResult<String> {
        let exe_path = std::env::current_exe().map_err(|e| {
            ApplicationError::AliasRegistry(format!("cannot resolve current executable: {e}"))
        })?;
        let link = Self::symlink_path()?;
        if let Some(parent) = link.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                ApplicationError::AliasRegistry(format!("failed to create dir: {e}"))
            })?;
        }
        let _ = std::fs::remove_file(&link);
        symlink(&exe_path, &link).map_err(|e| {
            ApplicationError::AliasRegistry(format!("failed to create symlink: {e}"))
        })?;
        Ok(format!(
            "Registered 'ss' CLI alias at {} -> {}",
            link.display(),
            exe_path.display()
        ))
    }

    fn unregister_alias(&self) -> AppResult<String> {
        let link = Self::symlink_path()?;
        let _ = std::fs::remove_file(&link);
        Ok(format!("Removed 'ss' CLI alias at {}", link.display()))
    }
}
