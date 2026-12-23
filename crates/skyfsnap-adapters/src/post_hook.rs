//! Optional External CLI Action Hook (`ShellPostActionHook`).
//! Replaces ShareX's 80+ bloated cloud uploader plugins with 0 KB binary overhead:
//! users can configure any command template containing `{file}` (e.g. `rclone copy "{file}" gdrive:snaps`).

use std::path::Path;
use std::process::Command;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::PostActionHookPort;

#[derive(Default)]
pub struct ShellPostActionHook;

impl ShellPostActionHook {
    pub fn new() -> Self {
        Self
    }

    pub fn expand_template(command_template: &str, file_path: &Path) -> String {
        command_template.replace("{file}", &file_path.to_string_lossy())
    }
}

impl PostActionHookPort for ShellPostActionHook {
    fn execute_hook(&self, command_template: &str, file_path: &Path) -> AppResult<()> {
        let trimmed = command_template.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let expanded = Self::expand_template(trimmed, file_path);

        #[cfg(windows)]
        let mut cmd = {
            let mut c = Command::new("cmd");
            c.args(["/C", &expanded]);
            c
        };

        #[cfg(not(windows))]
        let mut cmd = {
            let mut c = Command::new("sh");
            c.args(["-c", &expanded]);
            c
        };

        cmd.spawn()
            .map_err(|e| ApplicationError::Storage(format!("post-action hook failed: {e}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn expands_file_placeholder_and_ignores_empty_template() {
        let p = PathBuf::from("C:\\Snaps\\shot.png");
        assert_eq!(
            ShellPostActionHook::expand_template("rclone copy \"{file}\" remote:", &p),
            "rclone copy \"C:\\Snaps\\shot.png\" remote:"
        );
        assert!(ShellPostActionHook::new().execute_hook("   ", &p).is_ok());
    }
}
