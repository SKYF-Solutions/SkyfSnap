//! Layer 3 Adapter tests for `IniConfigRepository`.

use std::env;
use std::fs;

use skyfsnap_adapters::config_ini::IniConfigRepository;
use skyfsnap_application::ports::system::ConfigRepositoryPort;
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
    assert_eq!(parsed.hotkeys.len(), 1);
    assert_eq!(parsed.hotkeys[0].format(), "Ctrl+Alt+S");
}
