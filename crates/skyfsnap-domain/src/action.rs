//! Core user actions and launch commands.

/// High-level action triggered by a hotkey, tray menu item, CLI flag, or single-instance IPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum AppAction {
    CaptureRegion = 1,
    CaptureFullscreen = 2,
    CaptureActiveWindow = 3,
    RecordRegion = 4,
    PinClipboard = 5,
    OcrRegion = 6,
    OpenSettings = 7,
    Ping = 8,
    Quit = 9,
    CaptureLastRegion = 10,
    CaptureScrolling = 11,
    CheckUpdates = 12,
}

impl AppAction {
    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            1 => Some(Self::CaptureRegion),
            2 => Some(Self::CaptureFullscreen),
            3 => Some(Self::CaptureActiveWindow),
            4 => Some(Self::RecordRegion),
            5 => Some(Self::PinClipboard),
            6 => Some(Self::OcrRegion),
            7 => Some(Self::OpenSettings),
            8 => Some(Self::Ping),
            9 => Some(Self::Quit),
            10 => Some(Self::CaptureLastRegion),
            11 => Some(Self::CaptureScrolling),
            12 => Some(Self::CheckUpdates),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CaptureRegion => "Capture Region",
            Self::CaptureFullscreen => "Capture Fullscreen",
            Self::CaptureActiveWindow => "Capture Active Window",
            Self::RecordRegion => "Record Video Region",
            Self::PinClipboard => "Pin Clipboard Image",
            Self::OcrRegion => "Quick OCR",
            Self::OpenSettings => "Settings",
            Self::Ping => "Ping",
            Self::Quit => "Quit skyfSnap",
            Self::CaptureLastRegion => "Capture Last Region",
            Self::CaptureScrolling => "Scrolling Capture",
            Self::CheckUpdates => "Check for updates",
        }
    }
}

/// High-level command representing how `skyfSnap` was invoked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchCommand {
    /// Start in tray if primary instance; otherwise forward `AppAction` to existing instance.
    RunOrTrigger(AppAction),
    /// Start resident in system tray without triggering capture immediately.
    StartBackground,
    /// Register quick-launch `ss` alias & launcher entry.
    RegisterAlias,
    /// Unregister quick-launch `ss` alias & launcher entry.
    UnregisterAlias,
    /// Display concise help text.
    ShowHelp,
    /// Display version string.
    ShowVersion,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_roundtrip_all_variants() {
        for code in 1..=12 {
            let action = AppAction::from_u32(code).expect("valid code");
            assert_eq!(action as u32, code);
            assert!(!action.label().is_empty());
        }
        assert_eq!(AppAction::from_u32(0), None);
        assert_eq!(AppAction::from_u32(13), None);
    }
}
