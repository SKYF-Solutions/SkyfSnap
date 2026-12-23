//! macOS Settings Control Hub stub (AppKit NSWindow).

use skyfsnap_application::ports::system::{SettingsCallbacks, SettingsWindowPort};
use skyfsnap_domain::settings::AppSettings;

#[derive(Default)]
pub struct MacOsSettingsWindow;

impl MacOsSettingsWindow {
    pub fn new() -> Self {
        Self
    }
}

impl SettingsWindowPort for MacOsSettingsWindow {
    fn open_settings(&self, _current: AppSettings, _callbacks: SettingsCallbacks) {
        // Native AppKit settings window will be wired on macOS.
    }
}
