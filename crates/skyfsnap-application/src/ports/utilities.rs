//! Outbound ports for Milestone 3 & 5 productivity utilities:
//! Pin to Screen, Offline Native OCR, Pure-Rust QR Decoder, Disk-backed Quick History,
//! Scrolling Capture, and External CLI Action Hooks.

use std::path::{Path, PathBuf};

use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::pii::OcrWordBox;

use crate::error::AppResult;

/// Spawns a floating Always-on-Top borderless window displaying a pinned screenshot
/// with scroll-wheel zoom, Ctrl+wheel opacity, and Ghost Click-Through mode.
pub trait PinWindowPort {
    fn spawn_pin_window(&self, image: PixelBuffer) -> AppResult<()>;
}

/// Output of native offline OCR (`Windows.Media.Ocr` / macOS `Vision VNRecognizeTextRequest`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrRecognition {
    pub full_text: String,
    pub words: Vec<OcrWordBox>,
}

/// Zero-bloat native offline OCR engine supporting Vietnamese + English + word bounding boxes.
pub trait OcrEnginePort {
    fn recognize_text(&self, image: &PixelBuffer) -> AppResult<OcrRecognition>;
}

/// Cross-platform pure-Rust QR code decoder.
pub trait QrDecoderPort {
    fn decode_qr_codes(&self, image: &PixelBuffer) -> AppResult<Vec<String>>;
}

/// Metadata record persisted in `history.jsonl` (0 MB idle RAM — thumbnails live on disk).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub timestamp: String,
    pub width: u32,
    pub height: u32,
    pub file_path: PathBuf,
    pub kind: String,
}

/// Disk-backed rolling capture history (retains latest N captures on disk, 0 MB idle RAM).
pub trait HistoryStorePort {
    fn record_capture(&self, entry: HistoryEntry) -> AppResult<()>;
    fn list_recent(&self, limit: usize) -> AppResult<Vec<HistoryEntry>>;
}

/// Pure-Rust scrolling image stitcher that detects overlap & ignores static top/bottom headers.
pub trait ImageStitcherPort {
    fn stitch_vertical(&self, frames: &[PixelBuffer]) -> AppResult<PixelBuffer>;
}

/// OS scrolling automation port that captures sequential frames while sending wheel scrolls
/// until content stops moving or the user presses Escape.
pub trait ScrollCapturePort {
    fn capture_scroll_frames(&self, region: Rect, max_frames: usize)
        -> AppResult<Vec<PixelBuffer>>;
}

/// Runs an optional user-configured post-capture external CLI command (`{file}` placeholder).
pub trait PostActionHookPort {
    fn execute_hook(&self, command_template: &str, file_path: &Path) -> AppResult<()>;
}
