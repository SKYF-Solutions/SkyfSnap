use skyfsnap_application::ports::capture::ClipboardPort;
use skyfsnap_application::use_cases::pin_image::PinImageUseCase;
use skyfsnap_testkit::fakes::{FakeClipboard, FakeMemoryTrimmer, FakePinWindow};
use skyfsnap_testkit::fixtures::sample_pixel_buffer;

#[test]
fn pins_image_from_clipboard_and_trims_memory() {
    let clipboard = FakeClipboard::default();
    let pin = FakePinWindow::default();
    let mem = FakeMemoryTrimmer::default();

    let uc = PinImageUseCase::new(&clipboard, &pin, &mem);

    // Empty clipboard returns false without spawning any pin window.
    assert!(!uc.pin_from_clipboard().expect("empty clipboard"));
    assert!(pin.pinned_images.lock().expect("lock").is_empty());

    // Put an image into clipboard and pin it.
    let img = sample_pixel_buffer(320, 200);
    clipboard.write_image(&img, None).expect("write");

    assert!(uc.pin_from_clipboard().expect("pin from clipboard"));
    assert_eq!(*pin.pinned_images.lock().expect("lock"), vec![(320, 200)]);
    assert_eq!(mem.trim_calls.get(), 1);
}
