//! macOS Unix-socket IPC daemon event loop (M0 foundation; NSStatusItem + Carbon/CGEventTap in M1).

use std::io::Read;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::{ActionCallback, TrayHostPort};
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::settings::AppSettings;

use crate::single_instance::default_socket_path;

pub struct MacOsTrayHost {
    socket_path: PathBuf,
}

impl MacOsTrayHost {
    pub fn new() -> Self {
        Self::with_socket_path(default_socket_path())
    }

    pub fn with_socket_path(socket_path: PathBuf) -> Self {
        Self { socket_path }
    }
}

impl Default for MacOsTrayHost {
    fn default() -> Self {
        Self::new()
    }
}

impl TrayHostPort for MacOsTrayHost {
    fn run_event_loop(
        &self,
        _settings: &AppSettings,
        initial_action: Option<AppAction>,
        on_action: ActionCallback<'_>,
    ) -> AppResult<()> {
        let _ = std::fs::remove_file(&self.socket_path);
        let listener = UnixListener::bind(&self.socket_path).map_err(|e| {
            ApplicationError::TrayHost(format!(
                "failed to bind IPC socket '{}': {e}",
                self.socket_path.display()
            ))
        })?;
        let _guard = SocketGuard(self.socket_path.clone());

        if let Some(init) = initial_action {
            on_action(init);
            if init == AppAction::Quit {
                return Ok(());
            }
        }

        for stream in listener.incoming() {
            let Ok(mut conn) = stream else {
                continue;
            };
            let mut buf = [0u8; 4];
            if conn.read_exact(&mut buf).is_ok() {
                if let Some(action) = AppAction::from_u32(u32::from_le_bytes(buf)) {
                    on_action(action);
                    if action == AppAction::Quit {
                        break;
                    }
                }
            }
        }

        Ok(())
    }
}

struct SocketGuard(PathBuf);
impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
