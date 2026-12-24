//! Layer 4 OS Contract Test: changing hotkeys at runtime takes effect without a restart.

#![cfg(windows)]

use std::thread;
use std::time::Duration;

use skyfsnap_application::ports::system::TrayHostPort;
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::hotkey::{HotkeyBinding, KeyCode, Modifiers};
use skyfsnap_domain::settings::AppSettings;
use skyfsnap_infra_win::single_instance::Win32SingleInstance;
use skyfsnap_infra_win::tray_hotkey::Win32TrayHost;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_SHIFT, VK_F9,
};

const PROBE_ID: i32 = 900;

/// Try to own Ctrl+Alt+Shift+`vk` from this thread; `false` means somebody else holds it.
fn grab(vk: u32) -> bool {
    unsafe {
        RegisterHotKey(
            HWND::default(),
            PROBE_ID,
            MOD_CONTROL | MOD_ALT | MOD_SHIFT,
            vk,
        )
    }
    .is_ok()
}

fn release() {
    let _ = unsafe { UnregisterHotKey(HWND::default(), PROBE_ID) };
}

fn is_free(vk: u32) -> bool {
    let ok = grab(vk);
    if ok {
        release();
    }
    ok
}

#[test]
fn hotkey_changes_apply_to_the_running_instance() {
    let mods = Modifiers::CTRL
        .union(Modifiers::ALT)
        .union(Modifiers::SHIFT);
    let bind = |key| HotkeyBinding::new(1, AppAction::RecordRegion, mods, key);
    let f9 = u32::from(VK_F9.0);
    let (f10, f11) = (f9 + 1, f9 + 2);
    if !(is_free(f9) && is_free(f10) && is_free(f11)) {
        eprintln!("skipped: test chords are unavailable in this session");
        return;
    }

    let class = format!("skyfSnap_HotkeyReload_{}", std::process::id());
    let class_bg = class.clone();
    let initial = bind(KeyCode::F9);
    let host = thread::spawn(move || {
        let settings = AppSettings {
            hotkeys: vec![initial],
            ..Default::default()
        };
        Win32TrayHost::headless_with_hotkeys_for_test(class_bg)
            .run_event_loop(&settings, None, &mut |_| {})
            .expect("loop exits cleanly");
    });
    let ready = (0..100).any(|_| {
        thread::sleep(Duration::from_millis(10));
        Win32SingleInstance::post_action_to_window(&class, AppAction::Ping).expect("post ok")
            && !is_free(f9)
    });
    assert!(ready, "initial hotkey was not registered");

    let failed = Win32TrayHost::reload_hotkeys(&class, &[bind(KeyCode::F10)]).expect("reload");
    assert!(failed.is_empty());
    assert!(is_free(f9), "old chord must be released");
    assert!(!is_free(f10), "new chord must be active immediately");

    // A chord owned by someone else is reported instead of silently ignored.
    assert!(grab(f11));
    let failed = Win32TrayHost::reload_hotkeys(&class, &[bind(KeyCode::F11)]).expect("reload");
    release();
    assert_eq!(failed, vec![bind(KeyCode::F11)]);

    Win32SingleInstance::post_action_to_window(&class, AppAction::Quit).expect("quit");
    host.join().expect("host joined");
}
