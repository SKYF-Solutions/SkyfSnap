//! macOS VideoToolbox + ScreenCaptureKit video recorder stub.

use std::path::Path;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::recording::VideoRecorderPort;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::recording::{RecordingConfig, RecordingSummary};

#[derive(Default)]
pub struct MacOsVideoRecorder;

impl MacOsVideoRecorder {
    pub fn new() -> Self {
        Self
    }
}

impl VideoRecorderPort for MacOsVideoRecorder {
    fn record_region_interactive(
        &self,
        _region: Rect,
        _config: &RecordingConfig,
        _output_path: &Path,
    ) -> AppResult<Option<RecordingSummary>> {
        Err(ApplicationError::Unsupported(
            "ScreenCaptureKit + VideoToolbox recorder pending macOS hardware phase".to_string(),
        ))
    }
}
