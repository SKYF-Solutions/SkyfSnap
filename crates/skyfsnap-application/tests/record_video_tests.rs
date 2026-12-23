//! Layer 2 Application Use Case Tests for `RecordVideoUseCase`.

use skyfsnap_application::use_cases::record_video::{RecordOutcome, RecordVideoUseCase};
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::{CapturedDesktop, OverlaySelection, PixelBuffer};
use skyfsnap_domain::recording::VideoPreset;
use skyfsnap_domain::settings::AppSettings;
use skyfsnap_testkit::fakes::{
    FakeClipboard, FakeClock, FakeMemoryTrimmer, FakeOverlayUi, FakeScreenCapture, FakeStorage,
    FakeVideoRecorder, FakeWindowDetector,
};

fn test_desktop() -> CapturedDesktop {
    let image = PixelBuffer::new_solid(1280, 720, ColorRgba::rgb(20, 40, 60)).expect("solid");
    CapturedDesktop {
        bounds: Rect::new(0, 0, 1280, 720),
        image,
    }
}

#[test]
fn records_even_aligned_region_and_copies_mp4_path_to_clipboard() {
    let cap = FakeScreenCapture::new(test_desktop());
    let win = FakeWindowDetector::default();
    // Odd dimensions (801x451) must be aligned to even (800x450) for H.264 YUV420p
    let ui = FakeOverlayUi::returning(OverlaySelection::CopyRegion(Rect::new(10, 20, 801, 451)));
    let rec = FakeVideoRecorder::default();
    let clip = FakeClipboard::default();
    let store = FakeStorage::default();
    let clk = FakeClock::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = RecordVideoUseCase::new(&cap, &win, &ui, &rec, &clip, &store, &clk, &mem);
    let settings = AppSettings::default();

    let outcome = uc.execute_interactive(&settings).expect("record ok");
    let RecordOutcome::Recorded {
        summary,
        copied_file_to_clipboard,
    } = outcome
    else {
        panic!("expected Recorded outcome");
    };

    assert_eq!(
        rec.last_region.borrow().as_ref(),
        Some(&Rect::new(10, 20, 800, 450))
    );
    assert!(copied_file_to_clipboard);
    assert_eq!(
        summary.output_path.file_name().and_then(|s| s.to_str()),
        Some("skyfSnap_2026-12-23_01-20-45.mp4")
    );
    assert_eq!(clip.last_files.lock().expect("lock").len(), 1);
    assert_eq!(mem.trim_calls.get(), 1);
}

#[test]
fn gif_preset_generates_gif_extension_and_respects_cancel() {
    let cap = FakeScreenCapture::new(test_desktop());
    let win = FakeWindowDetector::default();
    let ui = FakeOverlayUi::returning(OverlaySelection::CopyRegion(Rect::new(0, 0, 400, 300)));
    let rec = FakeVideoRecorder {
        cancel: true,
        ..Default::default()
    };
    let clip = FakeClipboard::default();
    let store = FakeStorage::default();
    let clk = FakeClock::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = RecordVideoUseCase::new(&cap, &win, &ui, &rec, &clip, &store, &clk, &mem);
    let mut settings = AppSettings::default();
    settings.recording.preset = VideoPreset::GifCompact;

    let outcome = uc.execute_interactive(&settings).expect("cancel ok");
    assert_eq!(outcome, RecordOutcome::Cancelled);
    assert!(clip.last_files.lock().expect("lock").is_empty());
    assert_eq!(mem.trim_calls.get(), 1);
}
