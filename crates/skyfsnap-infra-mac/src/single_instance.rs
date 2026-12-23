//! macOS single-instance IPC via Unix Domain Socket (< 1ms action forwarding).

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::{SingleInstanceOutcome, SingleInstancePort};
use skyfsnap_domain::action::AppAction;

pub struct MacOsSingleInstance {
    socket_path: PathBuf,
}

impl MacOsSingleInstance {
    pub fn new() -> Self {
        Self::with_path(default_socket_path())
    }

    pub fn with_path(socket_path: PathBuf) -> Self {
        Self { socket_path }
    }

    pub fn socket_path(&self) -> &PathBuf {
        &self.socket_path
    }
}

impl Default for MacOsSingleInstance {
    fn default() -> Self {
        Self::new()
    }
}

impl SingleInstancePort for MacOsSingleInstance {
    fn acquire_or_forward(&self, action: AppAction) -> AppResult<SingleInstanceOutcome> {
        if let Ok(mut stream) = UnixStream::connect(&self.socket_path) {
            let bytes = (action as u32).to_le_bytes();
            stream.write_all(&bytes).map_err(|e| {
                ApplicationError::SingleInstance(format!("IPC socket write failed: {e}"))
            })?;
            return Ok(SingleInstanceOutcome::ForwardedToExisting);
        }

        // Remove stale socket file if previous process crashed
        let _ = std::fs::remove_file(&self.socket_path);
        Ok(SingleInstanceOutcome::Primary)
    }
}

pub fn default_socket_path() -> PathBuf {
    let user = std::env::var("USER").unwrap_or_else(|_| "default".to_string());
    std::env::temp_dir().join(format!("skyfsnap-{user}.sock"))
}
