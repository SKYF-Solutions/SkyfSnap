//! Outbound ports for hardware-accelerated video recording and pure-Rust GIF encoding.

use std::path::Path;

use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::recording::{RecordingConfig, RecordingSummary};

use crate::error::AppResult;

/// A single captured frame paired with its variable display duration (in centiseconds, 1/100s)
/// so static screen intervals coalesce into a single long-delay frame for ultra-compact GIFs.
#[derive(Debug, Clone)]
pub struct GifFrame {
    pub image: PixelBuffer,
    pub delay_cs: u16,
}

/// Pure-Rust adaptive-VFR animated GIF encoder port.
pub trait GifEncoderPort {
    fn encode_gif(&self, frames: &[GifFrame]) -> AppResult<Vec<u8>>;
}

/// Native OS interactive screen recorder (Windows Media Foundation / macOS VideoToolbox).
pub trait VideoRecorderPort {
    /// Run an interactive recording session for `region` (with floating HUD bar for Pause/Stop/Cancel),
    /// writing the encoded output to `output_path`. Returns `Ok(None)` if user cancelled.
    fn record_region_interactive(
        &self,
        region: Rect,
        config: &RecordingConfig,
        output_path: &Path,
    ) -> AppResult<Option<RecordingSummary>>;
}
