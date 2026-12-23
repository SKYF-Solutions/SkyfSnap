//! Use Case: Interactive screen region video/GIF recording with automatic clipboard file copy
//! (`CF_HDROP` / `FileURL`) for instant `Ctrl+V` sharing into Zalo, Discord, Slack, and Telegram.

use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::OverlaySelection;
use skyfsnap_domain::recording::{RecordingSession, RecordingSummary};
use skyfsnap_domain::settings::AppSettings;

use crate::error::AppResult;
use crate::ports::capture::{
    ClipboardPort, ClockPort, OverlayUiPort, ScreenCapturePort, StoragePort, WindowDetectorPort,
};
use crate::ports::recording::VideoRecorderPort;
use crate::ports::system::MemoryTrimmerPort;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordOutcome {
    Recorded {
        summary: RecordingSummary,
        copied_file_to_clipboard: bool,
    },
    Cancelled,
}

pub struct RecordVideoUseCase<'a, Cap, Win, Ui, Rec, Clip, Store, Clk, Mem>
where
    Cap: ScreenCapturePort,
    Win: WindowDetectorPort,
    Ui: OverlayUiPort,
    Rec: VideoRecorderPort,
    Clip: ClipboardPort,
    Store: StoragePort,
    Clk: ClockPort,
    Mem: MemoryTrimmerPort,
{
    capturer: &'a Cap,
    window_detector: &'a Win,
    overlay: &'a Ui,
    recorder: &'a Rec,
    clipboard: &'a Clip,
    storage: &'a Store,
    clock: &'a Clk,
    memory_trimmer: &'a Mem,
}

impl<'a, Cap, Win, Ui, Rec, Clip, Store, Clk, Mem>
    RecordVideoUseCase<'a, Cap, Win, Ui, Rec, Clip, Store, Clk, Mem>
where
    Cap: ScreenCapturePort,
    Win: WindowDetectorPort,
    Ui: OverlayUiPort,
    Rec: VideoRecorderPort,
    Clip: ClipboardPort,
    Store: StoragePort,
    Clk: ClockPort,
    Mem: MemoryTrimmerPort,
{
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        capturer: &'a Cap,
        window_detector: &'a Win,
        overlay: &'a Ui,
        recorder: &'a Rec,
        clipboard: &'a Clip,
        storage: &'a Store,
        clock: &'a Clk,
        memory_trimmer: &'a Mem,
    ) -> Self {
        Self {
            capturer,
            window_detector,
            overlay,
            recorder,
            clipboard,
            storage,
            clock,
            memory_trimmer,
        }
    }

    /// Let user pick a region (Smart Window or drag), align to even H.264 dimensions,
    /// record using hardware encoder / compact GIF, copy output file to clipboard (`CF_HDROP`),
    /// and trim working-set memory afterwards.
    pub fn execute_interactive(&self, settings: &AppSettings) -> AppResult<RecordOutcome> {
        let result = self.run_inner(settings);
        self.memory_trimmer.trim_working_set();
        result
    }

    /// Record an already-chosen screen region directly (used by Unified PrintScreen Mode Bar).
    pub fn execute_for_region(
        &self,
        raw_rect: Rect,
        settings: &AppSettings,
    ) -> AppResult<RecordOutcome> {
        let result = self.record_region_rect(raw_rect, settings);
        self.memory_trimmer.trim_working_set();
        result
    }

    fn run_inner(&self, settings: &AppSettings) -> AppResult<RecordOutcome> {
        // 1. Freeze screen briefly so user can select the recording region cleanly.
        let desktop = self.capturer.capture_virtual_desktop()?;
        let windows = self
            .window_detector
            .list_visible_windows()
            .unwrap_or_default();
        let selection = self.overlay.select_region(&desktop, &windows, true)?;
        // Drop large frozen desktop buffer immediately before starting the recording loop!
        drop(desktop);

        let raw_rect = match selection {
            OverlaySelection::CopyRegion(r)
            | OverlaySelection::SaveRegion(r)
            | OverlaySelection::RecordRegion(r) => r,
            _ => {
                return Ok(RecordOutcome::Cancelled);
            }
        };

        self.record_region_rect(raw_rect, settings)
    }

    fn record_region_rect(
        &self,
        raw_rect: Rect,
        settings: &AppSettings,
    ) -> AppResult<RecordOutcome> {
        let aligned_region = RecordingSession::align_even_rect(raw_rect)?;
        let now = self.clock.now_local();
        let ext = settings.recording.preset.extension();
        let filename = settings.filename_template.render_with_extension(
            now.year, now.month, now.day, now.hour, now.minute, now.second, ext,
        );
        let output_path = self
            .storage
            .reserve_unique_path(&settings.save_dir, &filename)?;

        let Some(summary) = self.recorder.record_region_interactive(
            aligned_region,
            &settings.recording,
            &output_path,
        )?
        else {
            return Ok(RecordOutcome::Cancelled);
        };

        let copied = if settings.recording.auto_copy_file_to_clipboard {
            self.clipboard
                .write_file_paths(std::slice::from_ref(&summary.output_path))?;
            true
        } else {
            false
        };

        Ok(RecordOutcome::Recorded {
            summary,
            copied_file_to_clipboard: copied,
        })
    }
}
