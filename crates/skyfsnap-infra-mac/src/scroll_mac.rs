//! macOS Scrolling Capture stub (`CGEventCreateScrollWheelEvent` + ScreenCaptureKit).

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::ScrollCapturePort;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct MacOsScrollCapturer;

impl MacOsScrollCapturer {
    pub fn new() -> Self {
        Self
    }
}

impl ScrollCapturePort for MacOsScrollCapturer {
    fn capture_scroll_frames(
        &self,
        _region: Rect,
        _max_frames: usize,
    ) -> AppResult<Vec<PixelBuffer>> {
        Err(ApplicationError::Unsupported(
            "macOS CGEvent scroll capture pending macOS hardware verification".to_string(),
        ))
    }
}
