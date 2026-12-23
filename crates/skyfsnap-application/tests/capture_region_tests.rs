//! Layer 2 Application Use Case Tests for `CaptureRegionUseCase` (with Beautifier, Editor & Toast).

use std::sync::Arc;

use skyfsnap_application::error::ApplicationError;
use skyfsnap_application::use_cases::capture_region::{CaptureOutcome, CaptureRegionUseCase};
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::{CapturedDesktop, OverlaySelection, PixelBuffer};
use skyfsnap_domain::settings::{AppSettings, ImageFormat};
use skyfsnap_testkit::fakes::{
    FakeBeautifier, FakeClipboard, FakeClock, FakeImageEncoder, FakeMemoryTrimmer, FakeOverlayUi,
    FakePreviewEditor, FakePreviewToast, FakeScreenCapture, FakeStorage, FakeWindowDetector,
};

fn test_desktop() -> CapturedDesktop {
    let image = PixelBuffer::new_solid(400, 300, ColorRgba::rgb(42, 128, 255)).expect("solid");
    CapturedDesktop {
        bounds: Rect::new(-200, 0, 400, 300),
        image,
    }
}

#[test]
fn interactive_copy_opens_preview_editor_applies_beautifier_and_copies_to_clipboard() {
    let cap = FakeScreenCapture::new(test_desktop());
    let win = FakeWindowDetector::default();
    let region = Rect::new(-100, 50, 120, 80);
    let ui = FakeOverlayUi::returning(OverlaySelection::CopyRegion(region));
    let clip = Arc::new(FakeClipboard::default());
    let enc = Arc::new(FakeImageEncoder::default());
    let beau = Arc::new(FakeBeautifier::default());
    let store = Arc::new(FakeStorage::default());
    let clk = Arc::new(FakeClock::default());
    let toast = FakePreviewToast::default();
    let editor = FakePreviewEditor {
        trigger_save_on_open: true,
        ..Default::default()
    };
    let mem = FakeMemoryTrimmer::default();

    let uc = CaptureRegionUseCase::new(
        &cap,
        &win,
        &ui,
        Arc::clone(&clip),
        Arc::clone(&enc),
        Arc::clone(&beau),
        Arc::clone(&store),
        Arc::clone(&clk),
        &toast,
        &editor,
        &mem,
    );
    let settings = AppSettings {
        auto_save: false,
        default_format: ImageFormat::Webp,
        ..Default::default()
    };

    let outcome = uc.execute_interactive(&settings).expect("capture ok");
    assert!(matches!(
        outcome,
        CaptureOutcome::Captured {
            region: r,
            copied_to_clipboard: true,
            saved_path: None,
        } if r == region
    ));

    assert_eq!(editor.opened_count.get(), 1);
    assert_eq!(editor.last_dimensions.get(), Some((120, 80)));
    assert_eq!(toast.shown_count.get(), 0);
    // Beautifier invoked on initial clipboard copy AND on editor save callback
    assert_eq!(*beau.apply_calls.lock().expect("lock"), 2);
    let saved = store.saved_files.lock().expect("lock");
    assert_eq!(saved.len(), 1);
    assert_eq!(
        saved[0].0.file_name().and_then(|s| s.to_str()),
        Some("skyfSnap_2026-12-23_01-20-45.webp")
    );
    assert_eq!(uc.last_region(), Some(region));
    assert_eq!(mem.trim_calls.get(), 1);
}

#[test]
fn toast_mode_is_used_when_editor_is_disabled() {
    let cap = FakeScreenCapture::new(test_desktop());
    let win = FakeWindowDetector::default();
    let region = Rect::new(-100, 50, 90, 60);
    let ui = FakeOverlayUi::returning(OverlaySelection::CopyRegion(region));
    let clip = Arc::new(FakeClipboard::default());
    let enc = Arc::new(FakeImageEncoder::default());
    let beau = Arc::new(FakeBeautifier::default());
    let store = Arc::new(FakeStorage::default());
    let clk = Arc::new(FakeClock::default());
    let toast = FakePreviewToast {
        click_save_immediately: true,
        ..Default::default()
    };
    let editor = FakePreviewEditor::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = CaptureRegionUseCase::new(
        &cap,
        &win,
        &ui,
        Arc::clone(&clip),
        Arc::clone(&enc),
        Arc::clone(&beau),
        Arc::clone(&store),
        Arc::clone(&clk),
        &toast,
        &editor,
        &mem,
    );
    let settings = AppSettings {
        auto_save: false,
        open_editor_after_capture: false,
        show_preview_toast: true,
        ..Default::default()
    };

    uc.execute_interactive(&settings).expect("capture ok");
    assert_eq!(editor.opened_count.get(), 0);
    assert_eq!(toast.shown_count.get(), 1);
    assert_eq!(store.saved_files.lock().expect("lock").len(), 1);
}

#[test]
fn interactive_cancel_does_not_touch_clipboard_editor_or_disk_but_still_trims_ram() {
    let cap = FakeScreenCapture::new(test_desktop());
    let win = FakeWindowDetector::default();
    let ui = FakeOverlayUi::returning(OverlaySelection::Cancelled);
    let clip = Arc::new(FakeClipboard::default());
    let enc = Arc::new(FakeImageEncoder::default());
    let beau = Arc::new(FakeBeautifier::default());
    let store = Arc::new(FakeStorage::default());
    let clk = Arc::new(FakeClock::default());
    let toast = FakePreviewToast::default();
    let editor = FakePreviewEditor::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = CaptureRegionUseCase::new(
        &cap,
        &win,
        &ui,
        Arc::clone(&clip),
        Arc::clone(&enc),
        Arc::clone(&beau),
        Arc::clone(&store),
        Arc::clone(&clk),
        &toast,
        &editor,
        &mem,
    );
    let outcome = uc
        .execute_interactive(&AppSettings::default())
        .expect("cancel ok");

    assert_eq!(outcome, CaptureOutcome::Cancelled);
    assert!(clip.last_image.lock().expect("lock").is_none());
    assert!(store.saved_files.lock().expect("lock").is_empty());
    assert_eq!(editor.opened_count.get(), 0);
    assert_eq!(toast.shown_count.get(), 0);
    assert_eq!(mem.trim_calls.get(), 1);
}

#[test]
fn color_picker_copies_uppercase_hex_to_clipboard() {
    let cap = FakeScreenCapture::new(test_desktop());
    let win = FakeWindowDetector::default();
    let picked = ColorRgba::rgb(0x0A, 0xBC, 0xEF);
    let ui = FakeOverlayUi::returning(OverlaySelection::CopyColor(picked));
    let clip = Arc::new(FakeClipboard::default());
    let enc = Arc::new(FakeImageEncoder::default());
    let beau = Arc::new(FakeBeautifier::default());
    let store = Arc::new(FakeStorage::default());
    let clk = Arc::new(FakeClock::default());
    let toast = FakePreviewToast::default();
    let editor = FakePreviewEditor::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = CaptureRegionUseCase::new(
        &cap,
        &win,
        &ui,
        Arc::clone(&clip),
        Arc::clone(&enc),
        Arc::clone(&beau),
        Arc::clone(&store),
        Arc::clone(&clk),
        &toast,
        &editor,
        &mem,
    );
    let outcome = uc
        .execute_interactive(&AppSettings::default())
        .expect("color pick ok");

    assert_eq!(
        outcome,
        CaptureOutcome::CopiedColor {
            color: picked,
            hex: "#0ABCEF".to_string()
        }
    );
    assert_eq!(
        clip.last_text.lock().expect("lock").as_deref(),
        Some("#0ABCEF")
    );
}

#[test]
fn last_region_fails_before_first_capture_then_reuses_exact_region() {
    let cap = FakeScreenCapture::new(test_desktop());
    let win = FakeWindowDetector::default();
    let region = Rect::new(-50, 20, 64, 48);
    let ui = FakeOverlayUi::returning(OverlaySelection::CopyRegion(region));
    let clip = Arc::new(FakeClipboard::default());
    let enc = Arc::new(FakeImageEncoder::default());
    let beau = Arc::new(FakeBeautifier::default());
    let store = Arc::new(FakeStorage::default());
    let clk = Arc::new(FakeClock::default());
    let toast = FakePreviewToast::default();
    let editor = FakePreviewEditor::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = CaptureRegionUseCase::new(
        &cap,
        &win,
        &ui,
        Arc::clone(&clip),
        Arc::clone(&enc),
        Arc::clone(&beau),
        Arc::clone(&store),
        Arc::clone(&clk),
        &toast,
        &editor,
        &mem,
    );
    let settings = AppSettings::default();

    assert_eq!(
        uc.execute_last_region(&settings),
        Err(ApplicationError::NoLastRegion)
    );

    uc.execute_interactive(&settings).expect("first capture");
    let repeat = uc.execute_last_region(&settings).expect("repeat capture");
    assert!(matches!(
        repeat,
        CaptureOutcome::Captured { region: r, copied_to_clipboard: true, .. } if r == region
    ));
    assert_eq!(cap.capture_calls.get(), 2);
}

#[test]
fn active_window_capture_uses_foreground_bounds() {
    let cap = FakeScreenCapture::new(test_desktop());
    let win = FakeWindowDetector {
        windows: vec![],
        active: Some(Rect::new(-150, 10, 100, 90)),
    };
    let ui = FakeOverlayUi::returning(OverlaySelection::Cancelled);
    let clip = Arc::new(FakeClipboard::default());
    let enc = Arc::new(FakeImageEncoder::default());
    let beau = Arc::new(FakeBeautifier::default());
    let store = Arc::new(FakeStorage::default());
    let clk = Arc::new(FakeClock::default());
    let toast = FakePreviewToast::default();
    let editor = FakePreviewEditor::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = CaptureRegionUseCase::new(
        &cap,
        &win,
        &ui,
        Arc::clone(&clip),
        Arc::clone(&enc),
        Arc::clone(&beau),
        Arc::clone(&store),
        Arc::clone(&clk),
        &toast,
        &editor,
        &mem,
    );
    let outcome = uc
        .execute_active_window(&AppSettings::default())
        .expect("active window ok");

    assert!(matches!(
        outcome,
        CaptureOutcome::Captured {
            region: Rect {
                x: -150,
                y: 10,
                width: 100,
                height: 90
            },
            copied_to_clipboard: true,
            ..
        }
    ));
}
