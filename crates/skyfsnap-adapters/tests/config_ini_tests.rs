//! Layer 3 Adapter tests for `IniConfigRepository`.

use std::env;
use std::fs;

use skyfsnap_adapters::config_ini::IniConfigRepository;
use skyfsnap_application::ports::system::ConfigRepositoryPort;
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::settings::{AppSettings, ImageFormat};

#[test]
fn roundtrip_save_and_load_ini_file() {
    let mut tmp = env::temp_dir();
    tmp.push(format!("skyfsnap_test_{}.ini", std::process::id()));
    let _ = fs::remove_file(&tmp);

    let repo = IniConfigRepository::new(tmp.clone());

    // Missing file gracefully yields valid defaults
    let defaults = repo.load_or_default().expect("default load ok");
    assert_eq!(defaults.default_format, ImageFormat::Png);

    let updated = AppSettings {
        default_format: ImageFormat::Webp,
        auto_save: true,
        launch_at_login: true,
        ..Default::default()
    };
    repo.save(&updated).expect("save ok");

    let reloaded = repo.load_or_default().expect("reload ok");
    assert_eq!(reloaded.default_format, ImageFormat::Webp);
    assert!(reloaded.auto_save);
    assert!(reloaded.launch_at_login);
    assert_eq!(reloaded.hotkeys.len(), updated.hotkeys.len());

    let _ = fs::remove_file(&tmp);
}

#[test]
fn malformed_lines_fall_back_gracefully() {
    let raw = r#"
# comment line
not_a_key_value_line
default_format=jpeg
filename_template=bad/slash/name
auto_save=yes
hotkey_capture=Ctrl+Alt+S
hotkey_record=INVALID_CHORD
"#;
    let parsed = IniConfigRepository::parse(raw);
    assert_eq!(parsed.default_format, ImageFormat::Jpeg);
    assert!(parsed.auto_save);
    // Invalid filename template ignored; keeps safe default
    assert_eq!(
        parsed.filename_template.as_str(),
        "skyfSnap_{YYYY-MM-DD}_{HH-mm-ss}"
    );
    assert_eq!(parsed.hotkeys[0].format(), "Ctrl+Alt+S");
    // Invalid chord falls back to the default binding instead of silently disabling the action
    assert_eq!(chords(&parsed, AppAction::RecordRegion), ["Ctrl+Shift+R"]);
}

fn chords(settings: &AppSettings, action: AppAction) -> Vec<String> {
    settings
        .hotkeys
        .iter()
        .filter(|hk| hk.action == action)
        .map(|hk| hk.format())
        .collect()
}

#[test]
fn missing_hotkey_gets_default_without_stealing_a_used_chord() {
    let old = IniConfigRepository::parse("hotkey_capture=Alt+A\nhotkey_record=Ctrl+Shift+R\n");
    assert_eq!(chords(&old, AppAction::CaptureRegion), ["Alt+A"]);
    assert_eq!(chords(&old, AppAction::CaptureScrolling), ["Ctrl+Shift+S"]);
    assert!(old.validate().is_ok());

    let taken = IniConfigRepository::parse("hotkey_capture=Ctrl+Shift+S\n");
    assert!(chords(&taken, AppAction::CaptureScrolling).is_empty());
    assert!(taken.validate().is_ok());
}

#[test]
fn hotkey_disabled_with_none_stays_disabled_after_roundtrip() {
    let parsed = IniConfigRepository::parse("hotkey_pin=none\n");
    assert!(chords(&parsed, AppAction::PinClipboard).is_empty());
    let again = IniConfigRepository::parse(&IniConfigRepository::serialize(&parsed));
    assert!(chords(&again, AppAction::PinClipboard).is_empty());
    assert_eq!(again.hotkeys.len(), parsed.hotkeys.len());
}

#[test]
fn language_follows_windows_on_new_installs_but_stays_vietnamese_for_older_configs() {
    use skyfsnap_domain::i18n::LanguageChoice;

    let older = IniConfigRepository::parse("theme=dark\n");
    assert_eq!(older.language, LanguageChoice::Vietnamese);

    let mut settings = AppSettings::default();
    assert_eq!(settings.language, LanguageChoice::Auto);
    for choice in [LanguageChoice::Auto, LanguageChoice::English] {
        settings.language = choice;
        let saved = IniConfigRepository::serialize(&settings);
        assert_eq!(IniConfigRepository::parse(&saved).language, choice);
    }
}
