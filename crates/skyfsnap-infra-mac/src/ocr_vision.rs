//! macOS Offline OCR Adapter stub (`Vision VNRecognizeTextRequest`, supports Vietnamese + English).

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::{OcrEnginePort, OcrRecognition};
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct MacOsVisionOcrAdapter;

impl MacOsVisionOcrAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl OcrEnginePort for MacOsVisionOcrAdapter {
    fn recognize_text(&self, _image: &PixelBuffer) -> AppResult<OcrRecognition> {
        Err(ApplicationError::Unsupported(
            "macOS Vision VNRecognizeTextRequest pending macOS hardware verification".to_string(),
        ))
    }
}
