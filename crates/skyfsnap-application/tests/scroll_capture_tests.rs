use skyfsnap_application::use_cases::scroll_capture::{ScrollCaptureOutcome, ScrollCaptureUseCase};
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::OverlaySelection;
use skyfsnap_testkit::fakes::{
    FakeMemoryTrimmer, FakeOverlayUi, FakeScreenCapture, FakeScrollCapturer, FakeStitcher,
    FakeWindowDetector,
};
use skyfsnap_testkit::fixtures::{sample_desktop, sample_pixel_buffer};

#[test]
fn scroll_capture_collects_frames_stitches_and_trims_memory() {
    let cap = FakeScreenCapture::new(sample_desktop());
    let win = FakeWindowDetector::default();
    let ui = FakeOverlayUi::returning(OverlaySelection::CopyRegion(Rect::new(20, 20, 300, 400)));
    let scroll = FakeScrollCapturer::default();
    scroll
        .frames
        .lock()
        .expect("lock")
        .extend([sample_pixel_buffer(300, 400), sample_pixel_buffer(300, 400)]);
    let stitcher = FakeStitcher;
    let mem = FakeMemoryTrimmer::default();

    let uc = ScrollCaptureUseCase::new(&cap, &win, &ui, &scroll, &stitcher, &mem);
    let outcome = uc.execute_interactive(12).expect("scroll ok");

    match outcome {
        ScrollCaptureOutcome::Stitched {
            image,
            region,
            frames_captured,
        } => {
            assert_eq!(frames_captured, 2);
            assert_eq!(region, Rect::new(20, 20, 300, 400));
            assert_eq!(image.width(), 300);
        }
        ScrollCaptureOutcome::Cancelled => panic!("expected stitched outcome"),
    }
    assert_eq!(mem.trim_calls.get(), 1);
}
