//! Layer 4 OS Contract Test (macOS): verifies Unix-socket single-instance IPC forwarding < 20ms.

#![cfg(target_os = "macos")]

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use skyfsnap_application::ports::system::{
    SingleInstanceOutcome, SingleInstancePort, TrayHostPort,
};
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::settings::AppSettings;
use skyfsnap_infra_mac::single_instance::MacOsSingleInstance;
use skyfsnap_infra_mac::tray_hotkey::MacOsTrayHost;

#[test]
fn macos_unix_socket_single_instance_forwards_under_20ms() {
    let sock = std::env::temp_dir().join(format!("skyfsnap_test_{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&sock);

    let received: Arc<Mutex<Vec<AppAction>>> = Arc::new(Mutex::new(Vec::new()));
    let received_bg = Arc::clone(&received);
    let sock_bg = sock.clone();

    let handle = thread::spawn(move || {
        let host = MacOsTrayHost::with_socket_path(sock_bg);
        let settings = AppSettings::default();
        host.run_event_loop(&settings, None, &mut |action| {
            received_bg.lock().expect("lock").push(action);
        })
        .expect("macos IPC loop exited cleanly");
    });

    for _ in 0..50 {
        if sock.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(sock.exists(), "socket did not become ready");

    let client = MacOsSingleInstance::with_path(sock);
    let started = Instant::now();
    assert_eq!(
        client
            .acquire_or_forward(AppAction::CaptureRegion)
            .expect("forward capture"),
        SingleInstanceOutcome::ForwardedToExisting
    );
    let elapsed = started.elapsed();

    assert_eq!(
        client
            .acquire_or_forward(AppAction::Quit)
            .expect("forward quit"),
        SingleInstanceOutcome::ForwardedToExisting
    );

    handle.join().expect("thread joined");

    let actions = received.lock().expect("lock").clone();
    assert_eq!(actions, vec![AppAction::CaptureRegion, AppAction::Quit]);
    assert!(
        elapsed < Duration::from_millis(20),
        "IPC took {elapsed:?}, expected < 20ms"
    );
}
