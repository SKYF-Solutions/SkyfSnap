//! macOS `NSPanel` interactive capture overlay adapter.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::OverlayUiPort;
use skyfsnap_domain::image::{CapturedDesktop, OverlaySelection, WindowInfo};

#[derive(Default)]
pub struct MacOsOverlayHost;

impl MacOsOverlayHost {
    pub fn new() -> Self {
        Self
    }
}

impl OverlayUiPort for MacOsOverlayHost {
    fn select_region(
        &self,
        _desktop: &CapturedDesktop,
        _windows: &[WindowInfo],
        _instant_copy_on_release: bool,
    ) -> AppResult<OverlaySelection> {
        Err(ApplicationError::Unsupported(
            "AppKit NSPanel overlay pending macOS hardware verification".to_string(),
        ))
    }
}
