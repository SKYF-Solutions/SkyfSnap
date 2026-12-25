//! Zero-dependency human-readable `.ini` adapter implementing `ConfigRepositoryPort`.

use std::fs;
use std::path::{Path, PathBuf};

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::ConfigRepositoryPort;
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::beautifier::BackgroundPreset;
use skyfsnap_domain::hotkey::{default_hotkeys, HotkeyBinding};
use skyfsnap_domain::i18n::LanguageChoice;
use skyfsnap_domain::recording::VideoPreset;
use skyfsnap_domain::settings::{AppSettings, AppTheme, FilenameTemplate, ImageFormat};

pub struct IniConfigRepository {
    path: PathBuf,
}

impl IniConfigRepository {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Resolve OS-conventional user config path (`%APPDATA%\skyfSnap\config.ini` on Windows,
    /// `~/Library/Application Support/skyfSnap/config.ini` on macOS).
    pub fn default_path() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                return PathBuf::from(appdata).join("skyfSnap").join("config.ini");
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(home) = std::env::var("HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("skyfSnap")
                    .join("config.ini");
            }
        }
        PathBuf::from("skyfSnap.ini")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn serialize(settings: &AppSettings) -> String {
        let mut out = String::with_capacity(512);
        out.push_str("# skyfSnap configuration\n");
        out.push_str(&format!("save_dir={}\n", settings.save_dir.display()));
        out.push_str(&format!(
            "filename_template={}\n",
            settings.filename_template.as_str()
        ));
        out.push_str(&format!(
            "default_format={}\n",
            settings.default_format.as_str()
        ));
        out.push_str(&format!(
            "auto_copy_clipboard={}\n",
            settings.auto_copy_clipboard
        ));
        out.push_str(&format!("auto_save={}\n", settings.auto_save));
        out.push_str(&format!(
            "instant_copy_on_release={}\n",
            settings.instant_copy_on_release
        ));
        out.push_str(&format!(
            "open_editor_after_capture={}\n",
            settings.open_editor_after_capture
        ));
        out.push_str(&format!(
            "show_preview_toast={}\n",
            settings.show_preview_toast
        ));
        out.push_str(&format!("launch_at_login={}\n", settings.launch_at_login));
        out.push_str(&format!("check_updates={}\n", settings.check_updates));
        out.push_str(&format!("theme={}\n", settings.theme.as_str()));
        out.push_str(&format!("language={}\n", settings.language.as_str()));
        out.push_str(&format!(
            "beautifier_enabled={}\n",
            settings.beautifier.enabled
        ));
        out.push_str(&format!(
            "beautifier_preset={}\n",
            settings.beautifier.preset.as_str()
        ));
        out.push_str(&format!(
            "beautifier_padding={}\n",
            settings.beautifier.padding
        ));
        out.push_str(&format!(
            "beautifier_radius={}\n",
            settings.beautifier.corner_radius
        ));
        out.push_str(&format!(
            "beautifier_outer_radius={}\n",
            settings.beautifier.outer_radius
        ));
        out.push_str(&format!(
            "beautifier_shadow={}\n",
            settings.beautifier.shadow
        ));
        out.push_str(&format!(
            "video_preset={}\n",
            settings.recording.preset.as_str()
        ));
        out.push_str(&format!(
            "video_show_cursor={}\n",
            settings.recording.show_cursor
        ));
        out.push_str(&format!(
            "video_record_audio={}\n",
            settings.recording.record_audio
        ));
        out.push_str(&format!(
            "video_auto_copy_file={}\n",
            settings.recording.auto_copy_file_to_clipboard
        ));
        if !settings.post_action_command.trim().is_empty() {
            out.push_str(&format!(
                "post_action_command={}\n",
                settings.post_action_command.trim()
            ));
        }
        for hk in &settings.hotkeys {
            let Some(key_name) = hotkey_key_name(hk.action) else {
                continue;
            };
            out.push_str(&format!("{key_name}={}\n", hk.format()));
        }
        // Keep deliberately disabled shortcuts disabled after a reload.
        for def in default_hotkeys() {
            if !settings.hotkeys.iter().any(|hk| hk.action == def.action) {
                if let Some(key_name) = hotkey_key_name(def.action) {
                    out.push_str(&format!("{key_name}=none\n"));
                }
            }
        }
        out
    }

    pub fn parse(input: &str) -> AppSettings {
        let mut settings = default_os_settings();
        // Files from before the language setting belong to people using the Vietnamese interface.
        settings.language = LanguageChoice::Vietnamese;
        let mut parsed_hotkeys: Vec<HotkeyBinding> = Vec::new();
        let mut disabled_hotkeys: Vec<&str> = Vec::new();
        let mut next_id = 1;

        for line in input.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            match k {
                _ if k.starts_with("hotkey_") && v.eq_ignore_ascii_case("none") => {
                    disabled_hotkeys.push(k);
                }
                "save_dir" if !v.is_empty() => settings.save_dir = PathBuf::from(v),
                "filename_template" => {
                    if let Ok(tpl) = FilenameTemplate::new(v) {
                        settings.filename_template = tpl;
                    }
                }
                "default_format" => {
                    if let Some(fmt) = ImageFormat::parse(v) {
                        settings.default_format = fmt;
                    }
                }
                "auto_copy_clipboard" => {
                    if let Some(b) = parse_bool(v) {
                        settings.auto_copy_clipboard = b;
                    }
                }
                "auto_save" => {
                    if let Some(b) = parse_bool(v) {
                        settings.auto_save = b;
                    }
                }
                "instant_copy_on_release" => {
                    if let Some(b) = parse_bool(v) {
                        settings.instant_copy_on_release = b;
                    }
                }
                "open_editor_after_capture" => {
                    if let Some(b) = parse_bool(v) {
                        settings.open_editor_after_capture = b;
                    }
                }
                "show_preview_toast" => {
                    if let Some(b) = parse_bool(v) {
                        settings.show_preview_toast = b;
                    }
                }
                "launch_at_login" => {
                    if let Some(b) = parse_bool(v) {
                        settings.launch_at_login = b;
                    }
                }
                "check_updates" => {
                    if let Some(b) = parse_bool(v) {
                        settings.check_updates = b;
                    }
                }
                "language" => {
                    if let Some(l) = LanguageChoice::parse(v) {
                        settings.language = l;
                    }
                }
                "theme" => {
                    if let Some(t) = AppTheme::parse(v) {
                        settings.theme = t;
                    }
                }
                "beautifier_enabled" => {
                    if let Some(b) = parse_bool(v) {
                        settings.beautifier.enabled = b;
                    }
                }
                "beautifier_preset" => {
                    if let Some(p) = BackgroundPreset::parse(v) {
                        settings.beautifier.preset = p;
                    }
                }
                "beautifier_padding" => {
                    if let Ok(p) = v.parse::<u32>() {
                        settings.beautifier.padding = p.clamp(12, 160);
                    }
                }
                "beautifier_radius" => {
                    if let Ok(r) = v.parse::<u32>() {
                        settings.beautifier.corner_radius = r.clamp(0, 48);
                    }
                }
                "beautifier_outer_radius" => {
                    if let Ok(r) = v.parse::<u32>() {
                        settings.beautifier.outer_radius = r.clamp(0, 64);
                    }
                }
                "beautifier_shadow" => {
                    if let Some(b) = parse_bool(v) {
                        settings.beautifier.shadow = b;
                    }
                }
                "video_preset" => {
                    if let Some(p) = VideoPreset::parse(v) {
                        settings.recording.preset = p;
                    }
                }
                "video_show_cursor" => {
                    if let Some(b) = parse_bool(v) {
                        settings.recording.show_cursor = b;
                    }
                }
                "video_record_audio" => {
                    if let Some(b) = parse_bool(v) {
                        settings.recording.record_audio = b;
                    }
                }
                "video_auto_copy_file" => {
                    if let Some(b) = parse_bool(v) {
                        settings.recording.auto_copy_file_to_clipboard = b;
                    }
                }
                "post_action_command" => {
                    settings.post_action_command = v.to_string();
                }
                "hotkey_capture" => push_hotkey(
                    &mut parsed_hotkeys,
                    &mut next_id,
                    AppAction::CaptureRegion,
                    v,
                ),
                "hotkey_last" => push_hotkey(
                    &mut parsed_hotkeys,
                    &mut next_id,
                    AppAction::CaptureLastRegion,
                    v,
                ),
                "hotkey_fullscreen" => push_hotkey(
                    &mut parsed_hotkeys,
                    &mut next_id,
                    AppAction::CaptureFullscreen,
                    v,
                ),
                "hotkey_window" => push_hotkey(
                    &mut parsed_hotkeys,
                    &mut next_id,
                    AppAction::CaptureActiveWindow,
                    v,
                ),
                "hotkey_record" => push_hotkey(
                    &mut parsed_hotkeys,
                    &mut next_id,
                    AppAction::RecordRegion,
                    v,
                ),
                "hotkey_pin" => push_hotkey(
                    &mut parsed_hotkeys,
                    &mut next_id,
                    AppAction::PinClipboard,
                    v,
                ),
                "hotkey_ocr" => {
                    push_hotkey(&mut parsed_hotkeys, &mut next_id, AppAction::OcrRegion, v)
                }
                "hotkey_scroll" => push_hotkey(
                    &mut parsed_hotkeys,
                    &mut next_id,
                    AppAction::CaptureScrolling,
                    v,
                ),
                _ => {}
            }
        }

        // Actions missing from the file (e.g. written by an older version) get their default
        // chord, unless disabled with `none` or the chord is already taken.
        let configured = parsed_hotkeys.clone();
        for def in default_hotkeys() {
            let disabled =
                hotkey_key_name(def.action).is_some_and(|n| disabled_hotkeys.contains(&n));
            let has_binding = configured.iter().any(|hk| hk.action == def.action);
            let chord_taken = parsed_hotkeys
                .iter()
                .any(|hk| hk.modifiers == def.modifiers && hk.key == def.key);
            if !disabled && !has_binding && !chord_taken {
                parsed_hotkeys.push(HotkeyBinding { id: next_id, ..def });
                next_id += 1;
            }
        }
        settings.hotkeys = parsed_hotkeys;
        settings
    }
}

impl ConfigRepositoryPort for IniConfigRepository {
    fn load_or_default(&self) -> AppResult<AppSettings> {
        match fs::read_to_string(&self.path) {
            Ok(content) => Ok(Self::parse(&content)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(default_os_settings()),
            Err(err) => Err(ApplicationError::ConfigIo(format!(
                "failed to read '{}': {err}",
                self.path.display()
            ))),
        }
    }

    fn save(&self, settings: &AppSettings) -> AppResult<()> {
        settings.validate()?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                ApplicationError::ConfigIo(format!(
                    "failed to create config dir '{}': {e}",
                    parent.display()
                ))
            })?;
        }
        fs::write(&self.path, Self::serialize(settings)).map_err(|e| {
            ApplicationError::ConfigIo(format!("failed to write '{}': {e}", self.path.display()))
        })
    }
}

fn hotkey_key_name(action: AppAction) -> Option<&'static str> {
    Some(match action {
        AppAction::CaptureRegion => "hotkey_capture",
        AppAction::CaptureLastRegion => "hotkey_last",
        AppAction::CaptureFullscreen => "hotkey_fullscreen",
        AppAction::CaptureActiveWindow => "hotkey_window",
        AppAction::RecordRegion => "hotkey_record",
        AppAction::PinClipboard => "hotkey_pin",
        AppAction::OcrRegion => "hotkey_ocr",
        AppAction::CaptureScrolling => "hotkey_scroll",
        _ => return None,
    })
}

fn push_hotkey(list: &mut Vec<HotkeyBinding>, next_id: &mut i32, action: AppAction, raw: &str) {
    if let Ok(hk) = HotkeyBinding::parse(*next_id, action, raw) {
        list.push(hk);
        *next_id += 1;
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn default_os_settings() -> AppSettings {
    let mut cfg = AppSettings::default();
    #[cfg(target_os = "windows")]
    if let Ok(profile) = std::env::var("USERPROFILE") {
        cfg.save_dir = PathBuf::from(profile).join("Pictures").join("skyfSnap");
    }
    #[cfg(not(target_os = "windows"))]
    if let Ok(home) = std::env::var("HOME") {
        cfg.save_dir = PathBuf::from(home).join("Pictures").join("skyfSnap");
    }
    cfg
}
