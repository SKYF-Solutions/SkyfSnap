//! macOS startup login item adapter stub (SMAppService / LaunchAgent).

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::system::StartupPort;

#[derive(Default)]
pub struct MacOsStartupManager;

impl MacOsStartupManager {
    pub fn new() -> Self {
        Self
    }
}

impl StartupPort for MacOsStartupManager {
    fn set_launch_at_login(&self, _enabled: bool) -> AppResult<()> {
        Ok(())
    }
}
