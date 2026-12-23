use skyfsnap_application::ports::utilities::OcrRecognition;
use skyfsnap_application::use_cases::run_ocr::{OcrRegionOutcome, RunOcrUseCase};
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::OverlaySelection;
use skyfsnap_domain::pii::{OcrWordBox, PiiKind};
use skyfsnap_testkit::fakes::{
    FakeClipboard, FakeMemoryTrimmer, FakeOcrEngine, FakeOverlayUi, FakeQrDecoder,
    FakeScreenCapture, FakeWindowDetector,
};
use skyfsnap_testkit::fixtures::{sample_desktop, sample_pixel_buffer};

#[test]
fn interactive_ocr_copies_text_to_clipboard_and_trims_ram() {
    let cap = FakeScreenCapture::new(sample_desktop());
    let win = FakeWindowDetector::default();
    let ui = FakeOverlayUi::returning(OverlaySelection::CopyRegion(Rect::new(10, 10, 100, 40)));
    let ocr = FakeOcrEngine::default();
    *ocr.result.lock().expect("lock") = Some(OcrRecognition {
        full_text: "Xin chào skyfSnap".to_string(),
        words: vec![
            OcrWordBox {
                text: "Xin".to_string(),
                bounds: Rect::new(5, 5, 30, 16),
            },
            OcrWordBox {
                text: "chào".to_string(),
                bounds: Rect::new(40, 5, 40, 16),
            },
        ],
    });
    let qr = FakeQrDecoder::default();
    let clip = FakeClipboard::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = RunOcrUseCase::new(&cap, &win, &ui, &ocr, &qr, &clip, &mem);
    let outcome = uc.execute_interactive().expect("ocr ok");

    assert_eq!(
        outcome,
        OcrRegionOutcome::Extracted {
            text: "Xin chào skyfSnap".to_string(),
            word_count: 2,
            qr_codes: vec![],
        }
    );
    assert_eq!(
        clip.last_text.lock().expect("lock").as_deref(),
        Some("Xin chào skyfSnap")
    );
    assert_eq!(mem.trim_calls.get(), 1);
}

#[test]
fn smart_redact_locates_email_and_api_key_boxes_and_qr_copies_url() {
    let cap = FakeScreenCapture::new(sample_desktop());
    let win = FakeWindowDetector::default();
    let ui = FakeOverlayUi::returning(OverlaySelection::Cancelled);
    let ocr = FakeOcrEngine::default();
    *ocr.result.lock().expect("lock") = Some(OcrRecognition {
        full_text: "user@test.vn sk-secret-1234567890".to_string(),
        words: vec![
            OcrWordBox {
                text: "user@test.vn".to_string(),
                bounds: Rect::new(10, 10, 90, 20),
            },
            OcrWordBox {
                text: "sk-secret-1234567890".to_string(),
                bounds: Rect::new(110, 10, 160, 20),
            },
        ],
    });
    let qr = FakeQrDecoder::default();
    qr.decoded
        .lock()
        .expect("lock")
        .push("https://skyfsnap.dev".to_string());
    let clip = FakeClipboard::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = RunOcrUseCase::new(&cap, &win, &ui, &ocr, &qr, &clip, &mem);
    let img = sample_pixel_buffer(400, 100);

    let boxes = uc.detect_smart_redact_boxes(&img).expect("redact ok");
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].kind, PiiKind::Email);
    assert_eq!(boxes[1].kind, PiiKind::ApiKey);

    let codes = uc.scan_qr_and_copy(&img).expect("qr ok");
    assert_eq!(codes, vec!["https://skyfsnap.dev"]);
    assert_eq!(
        clip.last_text.lock().expect("lock").as_deref(),
        Some("https://skyfsnap.dev")
    );
}
