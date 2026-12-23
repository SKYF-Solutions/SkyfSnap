//! macOS Floating Pin-to-Screen window stub (`NSPanel` floating level + `ignoresMouseEvents`).

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::PinWindowPort;
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct MacOsPinWindow;

impl MacOsPinWindow {
    pub fn new() -> Self {
        Self
    }
}

impl PinWindowPort for MacOsPinWindow {
    fn spawn_pin_window(&self, _image: PixelBuffer) -> AppResult<()> {
        Err(ApplicationError::Unsupported(
            "macOS NSPanel Pin-to-Screen pending macOS hardware verification".to_string(),
        ))
    }
}
