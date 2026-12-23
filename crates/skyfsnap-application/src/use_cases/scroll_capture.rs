//! Use Case: Automated Vertical Scrolling Capture (long webpages, chats, code files)
//! with overlap stitching that automatically ignores static top headers and bottom footers.

use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::{OverlaySelection, PixelBuffer};

use crate::error::AppResult;
use crate::ports::capture::{OverlayUiPort, ScreenCapturePort, WindowDetectorPort};
use crate::ports::system::MemoryTrimmerPort;
use crate::ports::utilities::{ImageStitcherPort, ScrollCapturePort};

#[derive(Debug, Clone)]
pub enum ScrollCaptureOutcome {
    Stitched {
        image: PixelBuffer,
        region: Rect,
        frames_captured: usize,
    },
    Cancelled,
}

pub struct ScrollCaptureUseCase<'a, Cap, Win, Ui, Scroll, Stitch, Mem>
where
    Cap: ScreenCapturePort,
    Win: WindowDetectorPort,
    Ui: OverlayUiPort,
    Scroll: ScrollCapturePort,
    Stitch: ImageStitcherPort,
    Mem: MemoryTrimmerPort,
{
    capturer: &'a Cap,
    window_detector: &'a Win,
    overlay: &'a Ui,
    scroll_capturer: &'a Scroll,
    stitcher: &'a Stitch,
    memory_trimmer: &'a Mem,
}

impl<'a, Cap, Win, Ui, Scroll, Stitch, Mem>
    ScrollCaptureUseCase<'a, Cap, Win, Ui, Scroll, Stitch, Mem>
where
    Cap: ScreenCapturePort,
    Win: WindowDetectorPort,
    Ui: OverlayUiPort,
    Scroll: ScrollCapturePort,
    Stitch: ImageStitcherPort,
    Mem: MemoryTrimmerPort,
{
    pub fn new(
        capturer: &'a Cap,
        window_detector: &'a Win,
        overlay: &'a Ui,
        scroll_capturer: &'a Scroll,
        stitcher: &'a Stitch,
        memory_trimmer: &'a Mem,
    ) -> Self {
        Self {
            capturer,
            window_detector,
            overlay,
            scroll_capturer,
            stitcher,
            memory_trimmer,
        }
    }

    /// Prompts user to select the scrollable region (or click a window), auto-scrolls & captures
    /// sequential frames (Esc to stop early), and stitches them into one seamless tall image.
    pub fn execute_interactive(&self, max_frames: usize) -> AppResult<ScrollCaptureOutcome> {
        let res = self.run_inner(max_frames.clamp(2, 40));
        self.memory_trimmer.trim_working_set();
        res
    }

    /// Run scrolling capture directly on an already-chosen region (Unified PrintScreen Mode Bar).
    pub fn execute_for_region(
        &self,
        region: Rect,
        max_frames: usize,
    ) -> AppResult<ScrollCaptureOutcome> {
        let res = self.run_region(region, max_frames.clamp(2, 40));
        self.memory_trimmer.trim_working_set();
        res
    }

    fn run_inner(&self, max_frames: usize) -> AppResult<ScrollCaptureOutcome> {
        let desktop = self.capturer.capture_virtual_desktop()?;
        let windows = self
            .window_detector
            .list_visible_windows()
            .unwrap_or_default();
        let selection = self.overlay.select_region(&desktop, &windows, true)?;
        drop(desktop);

        let region = match selection {
            OverlaySelection::CopyRegion(r)
            | OverlaySelection::SaveRegion(r)
            | OverlaySelection::ScrollRegion(r) => r,
            _ => {
                return Ok(ScrollCaptureOutcome::Cancelled);
            }
        };

        self.run_region(region, max_frames)
    }

    fn run_region(&self, region: Rect, max_frames: usize) -> AppResult<ScrollCaptureOutcome> {
        let frames = self
            .scroll_capturer
            .capture_scroll_frames(region, max_frames)?;
        if frames.is_empty() {
            return Ok(ScrollCaptureOutcome::Cancelled);
        }
        let frames_captured = frames.len();
        let stitched = self.stitcher.stitch_vertical(&frames)?;

        Ok(ScrollCaptureOutcome::Stitched {
            image: stitched,
            region,
            frames_captured,
        })
    }
}
