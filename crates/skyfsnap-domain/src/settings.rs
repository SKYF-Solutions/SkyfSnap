//! Application settings entity and filename template validation rules.

use std::path::PathBuf;

use crate::beautifier::BeautifierConfig;
use crate::error::DomainError;
use crate::hotkey::{default_hotkeys, validate_no_conflicts, HotkeyBinding};
use crate::i18n::LanguageChoice;
use crate::recording::RecordingConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTheme {
    Light,
    Dark,
}

impl AppTheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Webp,
    Jpeg,
}

impl ImageFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Jpeg => "jpeg",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Jpeg => "jpg",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "webp" => Some(Self::Webp),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            _ => None,
        }
    }
}

/// Validated filename template (forbids OS-illegal path characters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilenameTemplate(String);

impl FilenameTemplate {
    const FORBIDDEN_CHARS: &'static [char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

    pub fn new(raw: impl Into<String>) -> Result<Self, DomainError> {
        let s = raw.into();
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| Self::FORBIDDEN_CHARS.contains(&c)) {
            return Err(DomainError::InvalidFilenameTemplate(s));
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn render_with_extension(
        &self,
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
        extension: &str,
    ) -> String {
        let stem = self
            .0
            .replace("{YYYY}", &format!("{year:04}"))
            .replace("{MM}", &format!("{month:02}"))
            .replace("{DD}", &format!("{day:02}"))
            .replace("{YYYY-MM-DD}", &format!("{year:04}-{month:02}-{day:02}"))
            .replace("{HH-mm-ss}", &format!("{hour:02}-{minute:02}-{second:02}"))
            .replace("{HH}", &format!("{hour:02}"))
            .replace("{mm}", &format!("{minute:02}"))
            .replace("{ss}", &format!("{second:02}"));
        format!("{stem}.{extension}")
    }

    /// Render the filename template using structured timestamp components.
    pub fn render(
        &self,
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
        format: ImageFormat,
    ) -> String {
        self.render_with_extension(year, month, day, hour, minute, second, format.extension())
    }
}

impl Default for FilenameTemplate {
    fn default() -> Self {
        Self("skyfSnap_{YYYY-MM-DD}_{HH-mm-ss}".to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    pub save_dir: PathBuf,
    pub filename_template: FilenameTemplate,
    pub default_format: ImageFormat,
    pub auto_copy_clipboard: bool,
    pub auto_save: bool,
    pub instant_copy_on_release: bool,
    pub open_editor_after_capture: bool,
    pub show_preview_toast: bool,
    pub launch_at_login: bool,
    /// Ask GitHub once a day whether a newer version exists.
    pub check_updates: bool,
    pub theme: AppTheme,
    pub language: LanguageChoice,
    pub beautifier: BeautifierConfig,
    pub recording: RecordingConfig,
    /// Optional external CLI command executed after saving a file (`{file}` placeholder).
    pub post_action_command: String,
    pub hotkeys: Vec<HotkeyBinding>,
}

impl AppSettings {
    pub fn validate(&self) -> Result<(), DomainError> {
        validate_no_conflicts(&self.hotkeys)?;
        let _ = FilenameTemplate::new(self.filename_template.as_str())?;
        Ok(())
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            save_dir: PathBuf::from("Pictures").join("skyfSnap"),
            filename_template: FilenameTemplate::default(),
            default_format: ImageFormat::Png,
            auto_copy_clipboard: true,
            auto_save: false,
            instant_copy_on_release: true,
            open_editor_after_capture: true,
            show_preview_toast: false,
            launch_at_login: false,
            check_updates: true,
            theme: AppTheme::Light,
            language: LanguageChoice::Auto,
            beautifier: BeautifierConfig::default(),
            recording: RecordingConfig::default(),
            post_action_command: String::new(),
            hotkeys: default_hotkeys(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_rejects_illegal_filename_characters() {
        assert!(FilenameTemplate::new("").is_err());
        assert!(FilenameTemplate::new("bad/name").is_err());
        assert!(FilenameTemplate::new("bad:name*").is_err());
        assert!(FilenameTemplate::new("skyfSnap_{YYYY-MM-DD}_{HH-mm-ss}").is_ok());
    }

    #[test]
    fn template_renders_clean_filename() {
        let tpl = FilenameTemplate::default();
        let name = tpl.render(2026, 12, 23, 9, 5, 3, ImageFormat::Webp);
        assert_eq!(name, "skyfSnap_2026-12-23_09-05-03.webp");
    }

    #[test]
    fn default_settings_are_valid() {
        assert!(AppSettings::default().validate().is_ok());
    }
}
