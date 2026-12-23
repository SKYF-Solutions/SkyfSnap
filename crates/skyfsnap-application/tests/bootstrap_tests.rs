//! Layer 2 Application Use Case Tests using in-memory fakes from `skyfsnap-testkit`.

use skyfsnap_application::error::ApplicationError;
use skyfsnap_application::use_cases::bootstrap::{BootstrapOutcome, BootstrapUseCase};
use skyfsnap_application::use_cases::manage_alias::ManageAliasUseCase;
use skyfsnap_domain::action::{AppAction, LaunchCommand};
use skyfsnap_domain::error::DomainError;
use skyfsnap_domain::hotkey::{HotkeyBinding, KeyCode, Modifiers};
use skyfsnap_testkit::fakes::{
    FakeAliasRegistry, FakeConfigRepository, FakeMemoryTrimmer, FakeSingleInstance, FakeTrayHost,
};
use skyfsnap_testkit::fixtures::sample_settings;

#[test]
fn secondary_instance_forwards_capture_and_never_starts_tray() {
    let config = FakeConfigRepository::with_settings(sample_settings());
    let single = FakeSingleInstance::already_running();
    let alias = FakeAliasRegistry::default();
    let tray = FakeTrayHost::with_events(vec![]);
    let trimmer = FakeMemoryTrimmer::default();

    let uc = BootstrapUseCase::new(&config, &single, &alias, &tray, &trimmer);
    let outcome = uc
        .execute(LaunchCommand::RunOrTrigger(AppAction::CaptureRegion))
        .expect("should forward");

    assert_eq!(
        outcome,
        BootstrapOutcome::ForwardedToExisting(AppAction::CaptureRegion)
    );
    assert_eq!(
        *single.forwarded_actions.borrow(),
        vec![AppAction::CaptureRegion]
    );
    assert_eq!(tray.run_count.get(), 0);
}

#[test]
fn primary_instance_runs_tray_and_trims_working_set_after_actions() {
    let config = FakeConfigRepository::with_settings(sample_settings());
    let single = FakeSingleInstance::primary();
    let alias = FakeAliasRegistry::default();
    let tray = FakeTrayHost::with_events(vec![
        AppAction::CaptureRegion,
        AppAction::OcrRegion,
        AppAction::Quit,
    ]);
    let trimmer = FakeMemoryTrimmer::default();

    let uc = BootstrapUseCase::new(&config, &single, &alias, &tray, &trimmer);
    let outcome = uc
        .execute(LaunchCommand::StartBackground)
        .expect("should run cleanly");

    assert_eq!(
        outcome,
        BootstrapOutcome::ExitedCleanly { actions_handled: 3 }
    );
    assert_eq!(tray.run_count.get(), 1);
    assert_eq!(*tray.seen_initial_action.borrow(), None);
    // 1 startup trim + 2 non-quit action trims = 3
    assert_eq!(trimmer.trim_calls.get(), 3);
}

#[test]
fn quit_when_not_running_does_not_spawn_background_tray() {
    let config = FakeConfigRepository::with_settings(sample_settings());
    let single = FakeSingleInstance::primary();
    let alias = FakeAliasRegistry::default();
    let tray = FakeTrayHost::with_events(vec![]);
    let trimmer = FakeMemoryTrimmer::default();

    let uc = BootstrapUseCase::new(&config, &single, &alias, &tray, &trimmer);
    let outcome = uc
        .execute(LaunchCommand::RunOrTrigger(AppAction::Quit))
        .expect("should return friendly message");

    assert!(matches!(outcome, BootstrapOutcome::CommandMessage(_)));
    assert_eq!(tray.run_count.get(), 0);
}

#[test]
fn invalid_duplicate_hotkeys_in_config_are_rejected_before_tray_starts() {
    let mut bad = sample_settings();
    bad.hotkeys = vec![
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
    ];
    let config = FakeConfigRepository::with_settings(bad);
    let single = FakeSingleInstance::primary();
    let alias = FakeAliasRegistry::default();
    let tray = FakeTrayHost::with_events(vec![]);
    let trimmer = FakeMemoryTrimmer::default();

    let uc = BootstrapUseCase::new(&config, &single, &alias, &tray, &trimmer);
    let err = uc
        .execute(LaunchCommand::StartBackground)
        .expect_err("duplicate hotkeys must fail validation");

    assert!(matches!(
        err,
        ApplicationError::Domain(DomainError::DuplicateHotkey(_))
    ));
    assert_eq!(tray.run_count.get(), 0);
}

#[test]
fn register_and_unregister_alias_use_case() {
    let alias = FakeAliasRegistry::default();
    let uc = ManageAliasUseCase::new(&alias);

    assert!(!alias.registered.get());
    let msg = uc.register().expect("register ok");
    assert!(msg.contains("ss"));
    assert!(alias.registered.get());

    let msg2 = uc.unregister().expect("unregister ok");
    assert!(msg2.contains("ss"));
    assert!(!alias.registered.get());
}
