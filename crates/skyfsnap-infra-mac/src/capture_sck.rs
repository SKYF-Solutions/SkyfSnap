//! macOS ScreenCaptureKit capture adapter (M1 macOS native bridge placeholder — compiles clean on macOS CI).

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::ScreenCapturePort;
use skyfsnap_domain::image::CapturedDesktop;

#[derive(Default)]
pub struct MacOsScreenCapturer;

impl MacOsScreenCapturer {
    pub fn new() -> Self {
        Self
    }
}

impl ScreenCapturePort for MacOsScreenCapturer {
    fn capture_virtual_desktop(&self) -> AppResult<CapturedDesktop> {
        Err(ApplicationError::Unsupported(
            "ScreenCaptureKit bridge pending macOS hardware verification".to_string(),
        ))
    }
}
