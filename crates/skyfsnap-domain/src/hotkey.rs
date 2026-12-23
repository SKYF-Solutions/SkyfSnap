//! Cross-platform hotkey value objects and conflict validation.

use std::collections::HashSet;

use crate::action::AppAction;
use crate::error::DomainError;

/// Keyboard modifier bitflags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const CTRL: Self = Self(1 << 0);
    pub const ALT: Self = Self(1 << 1);
    pub const SHIFT: Self = Self(1 << 2);
    /// Windows key on Windows, Command (⌘) key on macOS.
    pub const SUPER: Self = Self(1 << 3);

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Platform-neutral logical key codes for global shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    PrintScreen,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Letter(char),
    Digit(char),
}

/// A single global shortcut binding mapped to an `AppAction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HotkeyBinding {
    pub id: i32,
    pub action: AppAction,
    pub modifiers: Modifiers,
    pub key: KeyCode,
}

impl HotkeyBinding {
    pub const fn new(id: i32, action: AppAction, modifiers: Modifiers, key: KeyCode) -> Self {
        Self {
            id,
            action,
            modifiers,
            key,
        }
    }

    /// Canonical string representation such as `Ctrl+Shift+R` or `PrintScreen`.
    pub fn format(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(4);
        if self.modifiers.contains(Modifiers::CTRL) {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers.contains(Modifiers::ALT) {
            parts.push("Alt".to_string());
        }
        if self.modifiers.contains(Modifiers::SHIFT) {
            parts.push("Shift".to_string());
        }
        if self.modifiers.contains(Modifiers::SUPER) {
            parts.push("Super".to_string());
        }
        let key_str = match self.key {
            KeyCode::PrintScreen => "PrintScreen".to_string(),
            KeyCode::F1 => "F1".to_string(),
            KeyCode::F2 => "F2".to_string(),
            KeyCode::F3 => "F3".to_string(),
            KeyCode::F4 => "F4".to_string(),
            KeyCode::F5 => "F5".to_string(),
            KeyCode::F6 => "F6".to_string(),
            KeyCode::F7 => "F7".to_string(),
            KeyCode::F8 => "F8".to_string(),
            KeyCode::F9 => "F9".to_string(),
            KeyCode::F10 => "F10".to_string(),
            KeyCode::F11 => "F11".to_string(),
            KeyCode::F12 => "F12".to_string(),
            KeyCode::Letter(c) => c.to_ascii_uppercase().to_string(),
            KeyCode::Digit(c) => c.to_string(),
        };
        parts.push(key_str);
        parts.join("+")
    }

    pub fn parse(id: i32, action: AppAction, text: &str) -> Result<Self, DomainError> {
        let mut modifiers = Modifiers::NONE;
        let mut key: Option<KeyCode> = None;

        for token in text.split('+').map(str::trim).filter(|t| !t.is_empty()) {
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers = modifiers.union(Modifiers::CTRL),
                "alt" | "option" => modifiers = modifiers.union(Modifiers::ALT),
                "shift" => modifiers = modifiers.union(Modifiers::SHIFT),
                "super" | "win" | "cmd" | "command" | "meta" => {
                    modifiers = modifiers.union(Modifiers::SUPER)
                }
                "printscreen" | "prtsc" | "prtsrc" => key = Some(KeyCode::PrintScreen),
                "f1" => key = Some(KeyCode::F1),
                "f2" => key = Some(KeyCode::F2),
                "f3" => key = Some(KeyCode::F3),
                "f4" => key = Some(KeyCode::F4),
                "f5" => key = Some(KeyCode::F5),
                "f6" => key = Some(KeyCode::F6),
                "f7" => key = Some(KeyCode::F7),
                "f8" => key = Some(KeyCode::F8),
                "f9" => key = Some(KeyCode::F9),
                "f10" => key = Some(KeyCode::F10),
                "f11" => key = Some(KeyCode::F11),
                "f12" => key = Some(KeyCode::F12),
                other if other.len() == 1 => {
                    let ch = other
                        .chars()
                        .next()
                        .ok_or_else(|| DomainError::InvalidHotkey(text.to_string()))?;
                    if ch.is_ascii_alphabetic() {
                        key = Some(KeyCode::Letter(ch.to_ascii_uppercase()));
                    } else if ch.is_ascii_digit() {
                        key = Some(KeyCode::Digit(ch));
                    } else {
                        return Err(DomainError::InvalidHotkey(text.to_string()));
                    }
                }
                _ => return Err(DomainError::InvalidHotkey(text.to_string())),
            }
        }

        let key = key.ok_or_else(|| DomainError::InvalidHotkey(text.to_string()))?;
        Ok(Self::new(id, action, modifiers, key))
    }
}

/// Validate that no two bindings share the exact same modifier + key chord.
pub fn validate_no_conflicts(bindings: &[HotkeyBinding]) -> Result<(), DomainError> {
    let mut seen: HashSet<(Modifiers, KeyCode)> = HashSet::with_capacity(bindings.len());
    for hk in bindings {
        if !seen.insert((hk.modifiers, hk.key)) {
            return Err(DomainError::DuplicateHotkey(hk.format()));
        }
    }
    Ok(())
}

/// OS-ergonomic default hotkey set.
pub fn default_hotkeys() -> Vec<HotkeyBinding> {
    #[cfg(target_os = "macos")]
    {
        vec![
            HotkeyBinding::new(
                1,
                AppAction::CaptureRegion,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('A'),
            ),
            HotkeyBinding::new(
                2,
                AppAction::RecordRegion,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('R'),
            ),
            HotkeyBinding::new(
                3,
                AppAction::PinClipboard,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('T'),
            ),
            HotkeyBinding::new(
                4,
                AppAction::OcrRegion,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('O'),
            ),
            HotkeyBinding::new(
                5,
                AppAction::CaptureScrolling,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('S'),
            ),
        ]
    }
    #[cfg(not(target_os = "macos"))]
    {
        vec![
            HotkeyBinding::new(
                1,
                AppAction::CaptureRegion,
                Modifiers::ALT,
                KeyCode::Letter('A'),
            ),
            HotkeyBinding::new(
                2,
                AppAction::CaptureRegion,
                Modifiers::NONE,
                KeyCode::PrintScreen,
            ),
            HotkeyBinding::new(
                3,
                AppAction::RecordRegion,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('R'),
            ),
            HotkeyBinding::new(
                4,
                AppAction::PinClipboard,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('T'),
            ),
            HotkeyBinding::new(
                5,
                AppAction::OcrRegion,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('O'),
            ),
            HotkeyBinding::new(
                6,
                AppAction::CaptureLastRegion,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('L'),
            ),
            HotkeyBinding::new(
                7,
                AppAction::CaptureScrolling,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('S'),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_hotkey() {
        let hk = HotkeyBinding::parse(1, AppAction::CaptureRegion, "Ctrl + Shift + s")
            .expect("valid hotkey");
        assert_eq!(hk.format(), "Ctrl+Shift+S");
        assert!(hk.modifiers.contains(Modifiers::CTRL));
        assert!(hk.modifiers.contains(Modifiers::SHIFT));
        assert_eq!(hk.key, KeyCode::Letter('S'));
    }

    #[test]
    fn reject_invalid_hotkey() {
        assert!(HotkeyBinding::parse(1, AppAction::CaptureRegion, "Ctrl+Shift").is_err());
        assert!(HotkeyBinding::parse(1, AppAction::CaptureRegion, "Ctrl+InvalidKey").is_err());
    }

    #[test]
    fn detect_duplicate_hotkey_conflict() {
        let a = HotkeyBinding::new(
            1,
            AppAction::CaptureRegion,
            Modifiers::ALT,
            KeyCode::Letter('A'),
        );
        let b = HotkeyBinding::new(
            2,
            AppAction::RecordRegion,
            Modifiers::ALT,
            KeyCode::Letter('A'),
        );
        assert!(matches!(
            validate_no_conflicts(&[a, b]),
            Err(DomainError::DuplicateHotkey(_))
        ));
    }

    #[test]
    fn default_hotkeys_have_no_conflicts() {
        assert!(validate_no_conflicts(&default_hotkeys()).is_ok());
    }
}
