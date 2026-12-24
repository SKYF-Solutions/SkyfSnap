//! Layer 1 (Domain): Video & GIF recording presets, even-dimension alignment, and recording state machine.

use crate::i18n::tr;
use std::path::PathBuf;

use crate::error::DomainError;
use crate::geometry::Rect;

/// Curated recording profiles prioritizing crisp UI text at minimal file size for messaging apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoPreset {
    /// H.264 High/Main MP4 at 30fps with Adaptive VFR — ultra-small (< 8 MB) & crisp text for Zalo/Discord/Slack.
    ChatMp4,
    /// Smooth 60fps H.264 MP4 for UI animations and demos.
    Smooth60Mp4,
    /// Compact animated GIF (12fps, auto-scaled, static-frame coalesced) for instant inline chat loops.
    GifCompact,
}

impl VideoPreset {
    pub const ALL: [Self; 3] = [Self::ChatMp4, Self::Smooth60Mp4, Self::GifCompact];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ChatMp4 => "chat_mp4",
            Self::Smooth60Mp4 => "smooth_60_mp4",
            Self::GifCompact => "gif_compact",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::ChatMp4 => tr("Chat MP4 (Nhẹ)", "Chat MP4 (small)"),
            Self::Smooth60Mp4 => tr("60fps MP4 (Nét)", "60fps MP4 (sharp)"),
            Self::GifCompact => tr("GIF Gọn", "Compact GIF"),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::ChatMp4 | Self::Smooth60Mp4 => "mp4",
            Self::GifCompact => "gif",
        }
    }

    pub fn target_fps(self) -> u32 {
        match self {
            Self::ChatMp4 => 30,
            Self::Smooth60Mp4 => 60,
            Self::GifCompact => 12,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "chat_mp4" | "chat" | "mp4" => Some(Self::ChatMp4),
            "smooth_60_mp4" | "60fps" | "high" => Some(Self::Smooth60Mp4),
            "gif_compact" | "gif" => Some(Self::GifCompact),
            _ => None,
        }
    }

    /// Compute an adaptive target bitrate (bits/sec) tailored for crisp screen UI text
    /// without bloating file size.
    pub fn recommended_bitrate(self, width: u32, height: u32) -> u32 {
        let pixels = u64::from(width) * u64::from(height);
        match self {
            Self::ChatMp4 => {
                // ~1.4 Mbps at 1080p, ~800 Kbps at 720p — crisp UI text & tiny files (< 10 MB/min)
                let est = (pixels * 7) / 10;
                est.clamp(550_000, 2_800_000) as u32
            }
            Self::Smooth60Mp4 => {
                let est = (pixels * 15) / 10;
                est.clamp(1_200_000, 6_000_000) as u32
            }
            Self::GifCompact => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordingConfig {
    pub preset: VideoPreset,
    pub show_cursor: bool,
    pub record_audio: bool,
    pub auto_copy_file_to_clipboard: bool,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            preset: VideoPreset::ChatMp4,
            show_cursor: true,
            record_audio: true,
            auto_copy_file_to_clipboard: true,
        }
    }
}

/// Summary produced after a recording session finishes successfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingSummary {
    pub output_path: PathBuf,
    pub region: Rect,
    pub duration_ms: u64,
    pub file_bytes: u64,
    pub frames_encoded: u64,
    pub frames_skipped_static: u64,
}

/// Recording session lifecycle state machine enforcing valid transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingPhase {
    Idle,
    Recording,
    Paused,
    Stopped,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordingSession {
    phase: RecordingPhase,
    region: Rect,
}

impl RecordingSession {
    /// Align region width and height to even pixel dimensions required by H.264 / YUV420p encoders.
    pub fn align_even_rect(rect: Rect) -> Result<Rect, DomainError> {
        let even_w = rect.width & !1;
        let even_h = rect.height & !1;
        if even_w < 16 || even_h < 16 {
            return Err(DomainError::EmptyCaptureRegion);
        }
        Ok(Rect::new(rect.x, rect.y, even_w, even_h))
    }

    pub fn new(region: Rect) -> Result<Self, DomainError> {
        let aligned = Self::align_even_rect(region)?;
        Ok(Self {
            phase: RecordingPhase::Idle,
            region: aligned,
        })
    }

    pub const fn phase(&self) -> RecordingPhase {
        self.phase
    }

    pub const fn region(&self) -> Rect {
        self.region
    }

    pub fn start(&mut self) -> Result<(), DomainError> {
        if self.phase != RecordingPhase::Idle {
            return Err(DomainError::InvalidRecordingTransition);
        }
        self.phase = RecordingPhase::Recording;
        Ok(())
    }

    pub fn pause(&mut self) -> Result<(), DomainError> {
        if self.phase != RecordingPhase::Recording {
            return Err(DomainError::InvalidRecordingTransition);
        }
        self.phase = RecordingPhase::Paused;
        Ok(())
    }

    pub fn resume(&mut self) -> Result<(), DomainError> {
        if self.phase != RecordingPhase::Paused {
            return Err(DomainError::InvalidRecordingTransition);
        }
        self.phase = RecordingPhase::Recording;
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), DomainError> {
        if !matches!(
            self.phase,
            RecordingPhase::Recording | RecordingPhase::Paused
        ) {
            return Err(DomainError::InvalidRecordingTransition);
        }
        self.phase = RecordingPhase::Stopped;
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.phase = RecordingPhase::Cancelled;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_dimension_alignment_for_h264() {
        let aligned =
            RecordingSession::align_even_rect(Rect::new(10, 20, 1281, 723)).expect("aligned");
        assert_eq!(aligned, Rect::new(10, 20, 1280, 722));
        assert!(RecordingSession::align_even_rect(Rect::new(0, 0, 10, 10)).is_err());
    }

    #[test]
    fn recording_state_machine_enforces_valid_transitions() {
        let mut s = RecordingSession::new(Rect::new(0, 0, 640, 480)).expect("session");
        assert_eq!(s.phase(), RecordingPhase::Idle);
        // Cannot pause or stop before starting
        assert!(s.pause().is_err());
        assert!(s.stop().is_err());

        s.start().expect("start");
        assert_eq!(s.phase(), RecordingPhase::Recording);
        assert!(s.start().is_err());

        s.pause().expect("pause");
        assert_eq!(s.phase(), RecordingPhase::Paused);
        s.resume().expect("resume");
        assert_eq!(s.phase(), RecordingPhase::Recording);

        s.stop().expect("stop");
        assert_eq!(s.phase(), RecordingPhase::Stopped);
        assert!(s.pause().is_err());
    }

    #[test]
    fn preset_roundtrip_and_bitrate_scaling() {
        for p in VideoPreset::ALL {
            assert_eq!(VideoPreset::parse(p.as_str()), Some(p));
        }
        let br_720 = VideoPreset::ChatMp4.recommended_bitrate(1280, 720);
        let br_1080 = VideoPreset::ChatMp4.recommended_bitrate(1920, 1080);
        assert!(br_720 < br_1080);
        assert!(br_1080 <= 2_800_000);
    }
}
