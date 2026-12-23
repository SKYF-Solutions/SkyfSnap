//! macOS Floating Preview Toast adapter stub (NSPanel preview in macOS phase).

use std::path::PathBuf;

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::capture::PreviewToastPort;
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct MacOsPreviewToast;

impl MacOsPreviewToast {
    pub fn new() -> Self {
        Self
    }
}

impl PreviewToastPort for MacOsPreviewToast {
    fn show_capture_preview(
        &self,
        _image: &PixelBuffer,
        _copied_to_clipboard: bool,
        _saved_path: Option<PathBuf>,
        _on_save: Box<dyn FnOnce() -> AppResult<PathBuf> + Send + 'static>,
        _on_copy: Box<dyn FnOnce() -> AppResult<()> + Send + 'static>,
    ) {
        // Native AppKit NSPanel toast will be wired on macOS.
    }
}
