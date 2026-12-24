//! Layer 2 Use Case Tests for `ManageSettingsUseCase`.

use skyfsnap_application::error::ApplicationError;
use skyfsnap_application::use_cases::manage_settings::ManageSettingsUseCase;
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::error::DomainError;
use skyfsnap_domain::hotkey::{HotkeyBinding, KeyCode, Modifiers};
use skyfsnap_domain::settings::{AppSettings, ImageFormat};
use skyfsnap_testkit::fakes::{FakeConfigRepository, FakeStartupPort};

#[test]
fn update_persists_settings_and_syncs_os_launch_at_login() {
    let repo = FakeConfigRepository::default();
    let startup = FakeStartupPort::default();
    let uc = ManageSettingsUseCase::new(&repo, &startup);

    let updated = AppSettings {
        default_format: ImageFormat::Webp,
        open_editor_after_capture: false,
        show_preview_toast: true,
        launch_at_login: true,
        ..Default::default()
    };

    let saved = uc.update(updated.clone()).expect("update ok");
    assert_eq!(saved, updated);
    assert_eq!(repo.save_count.get(), 1);
    assert!(startup.enabled.get());
    assert_eq!(startup.calls.get(), 1);
}

#[test]
fn update_rejects_conflicting_hotkeys_without_saving_or_touching_startup() {
    let repo = FakeConfigRepository::default();
    let startup = FakeStartupPort::default();
    let uc = ManageSettingsUseCase::new(&repo, &startup);

    let bad = AppSettings {
        launch_at_login: true,
        hotkeys: vec![
            HotkeyBinding::new(
                1,
                AppAction::CaptureRegion,
                Modifiers::ALT,
                KeyCode::Letter('A'),
            ),
            HotkeyBinding::new(
                2,
                AppAction::RecordRegion,
                Modifiers::ALT,
                KeyCode::Letter('A'),
            ),
        ],
        ..Default::default()
    };

    let err = uc.update(bad).expect_err("must reject duplicate hotkeys");
    assert!(matches!(
        err,
        ApplicationError::Domain(DomainError::DuplicateHotkey(_))
    ));
    assert_eq!(repo.save_count.get(), 0);
    assert_eq!(startup.calls.get(), 0);
}

#[test]
fn autostart_created_by_installer_survives_saving_an_unrelated_setting() {
    let repo = FakeConfigRepository::default();
    let startup = FakeStartupPort::default();
    startup.enabled.set(true); // installer wrote the OS entry; config still says `false`
    let uc = ManageSettingsUseCase::new(&repo, &startup);

    let mut settings = uc.load().expect("load ok");
    assert!(settings.launch_at_login);
    settings.default_format = ImageFormat::Webp;
    uc.update(settings.clone()).expect("update ok");
    assert!(startup.enabled.get());
    assert_eq!(startup.calls.get(), 0);

    settings.launch_at_login = false;
    uc.update(settings).expect("update ok");
    assert!(!startup.enabled.get());
}
