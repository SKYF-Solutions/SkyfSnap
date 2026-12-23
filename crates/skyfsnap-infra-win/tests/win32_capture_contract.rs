//! Layer 4 OS Contract Tests: verifies real Win32 Clipboard round-trip and screen capture speed.

#![cfg(windows)]

use std::time::Instant;

use skyfsnap_application::ports::capture::{ClipboardPort, ScreenCapturePort};
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_infra_win::capture_dxgi::Win32ScreenCapturer;
use skyfsnap_infra_win::clipboard::Win32ClipboardAdapter;

#[test]
fn win32_clipboard_text_and_image_write_succeed() {
    let clip = Win32ClipboardAdapter::new();
    let probe = "#00D4FF";
    clip.write_text(probe).expect("write text ok");
    let read_back = clip.read_text().expect("read text ok");
    assert_eq!(read_back.as_deref(), Some(probe));

    let img = PixelBuffer::new_solid(16, 16, ColorRgba::rgb(0, 212, 255)).expect("solid");
    clip.write_image(&img, None).expect("write CF_DIB ok");
}

#[test]
#[ignore = "Requires an interactive Windows desktop session (run with --ignored on dev machine)"]
fn win32_virtual_desktop_capture_smoke_benchmark() {
    let capturer = Win32ScreenCapturer::new();
    let started = Instant::now();
    let desktop = capturer
        .capture_virtual_desktop()
        .expect("desktop capture ok");
    let elapsed = started.elapsed();

    assert!(desktop.image.width() >= 320);
    assert!(desktop.image.height() >= 200);
    println!(
        "Captured {}x{} virtual desktop (origin {},{}) in {:?}",
        desktop.image.width(),
        desktop.image.height(),
        desktop.bounds.x,
        desktop.bounds.y,
        elapsed
    );
}
