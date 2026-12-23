//! Layer 4 OS Contract Test: verifies real Win32 single-instance mutex + PostMessageW IPC latency.

#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use skyfsnap_application::ports::system::{
    SingleInstanceOutcome, SingleInstancePort, TrayHostPort,
};
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::settings::AppSettings;
use skyfsnap_infra_win::single_instance::Win32SingleInstance;
use skyfsnap_infra_win::tray_hotkey::Win32TrayHost;

#[test]
fn win32_single_instance_forwards_actions_under_20ms() {
    let suffix = format!("test_{}", std::process::id());
    let mutex_name = format!("Local\\skyfSnap.ContractTest.{suffix}");
    let window_class = format!("skyfSnap_ContractTest_{suffix}");

    let primary = Win32SingleInstance::with_names(mutex_name.clone(), window_class.clone());
    assert_eq!(
        primary
            .acquire_or_forward(AppAction::Ping)
            .expect("primary acquires mutex"),
        SingleInstanceOutcome::Primary
    );

    let received: Arc<Mutex<Vec<AppAction>>> = Arc::new(Mutex::new(Vec::new()));
    let received_bg = Arc::clone(&received);
    let class_bg = window_class.clone();

    let handle = thread::spawn(move || {
        let host = Win32TrayHost::headless_for_test(class_bg);
        let settings = AppSettings::default();
        host.run_event_loop(&settings, None, &mut |action| {
            received_bg.lock().expect("lock").push(action);
        })
        .expect("headless win32 loop should exit cleanly");
    });

    // Wait briefly for the message window to register
    let mut ready = false;
    for _ in 0..50 {
        if Win32SingleInstance::post_action_to_window(&window_class, AppAction::Ping)
            .expect("post ok")
        {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(ready, "message window failed to become reachable");

    // Measure secondary instance forwarding latency
    let secondary = Win32SingleInstance::with_names(mutex_name, window_class);
    let started = Instant::now();
    assert_eq!(
        secondary
            .acquire_or_forward(AppAction::CaptureRegion)
            .expect("secondary forwards"),
        SingleInstanceOutcome::ForwardedToExisting
    );
    let elapsed = started.elapsed();

    assert_eq!(
        secondary
            .acquire_or_forward(AppAction::Quit)
            .expect("quit forwards"),
        SingleInstanceOutcome::ForwardedToExisting
    );

    handle.join().expect("event loop thread joined");

    let actions = received.lock().expect("lock").clone();
    assert_eq!(
        actions,
        vec![AppAction::Ping, AppAction::CaptureRegion, AppAction::Quit]
    );
    assert!(
        elapsed < Duration::from_millis(20),
        "IPC forwarding took {elapsed:?}, expected < 20ms"
    );
}
