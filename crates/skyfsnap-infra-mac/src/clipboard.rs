//! macOS Clipboard adapter (`pbcopy` / `NSPasteboard`).

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::ClipboardPort;
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct MacOsClipboardAdapter;

impl MacOsClipboardAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl ClipboardPort for MacOsClipboardAdapter {
    fn write_image(&self, _image: &PixelBuffer, _png_bytes: Option<&[u8]>) -> AppResult<()> {
        Err(ApplicationError::Unsupported(
            "NSPasteboard image bridge pending macOS hardware verification".to_string(),
        ))
    }

    fn read_image(&self) -> AppResult<Option<PixelBuffer>> {
        Ok(None)
    }

    fn write_text(&self, text: &str) -> AppResult<()> {
        let mut child = Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| ApplicationError::Clipboard(format!("pbcopy spawn failed: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .map_err(|e| ApplicationError::Clipboard(format!("pbcopy write failed: {e}")))?;
        }
        let _ = child.wait();
        Ok(())
    }

    fn write_file_paths(&self, _paths: &[PathBuf]) -> AppResult<()> {
        Err(ApplicationError::Unsupported(
            "NSPasteboard file URL bridge pending macOS hardware verification".to_string(),
        ))
    }
}
