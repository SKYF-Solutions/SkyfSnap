//! macOS visible window detector (`CGWindowListCopyWindowInfo` bridge).

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::capture::WindowDetectorPort;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::WindowInfo;

#[derive(Default)]
pub struct MacOsWindowDetector;

impl MacOsWindowDetector {
    pub fn new() -> Self {
        Self
    }
}

impl WindowDetectorPort for MacOsWindowDetector {
    fn list_visible_windows(&self) -> AppResult<Vec<WindowInfo>> {
        Ok(Vec::new())
    }

    fn active_window_bounds(&self) -> AppResult<Option<Rect>> {
        Ok(None)
    }
}
