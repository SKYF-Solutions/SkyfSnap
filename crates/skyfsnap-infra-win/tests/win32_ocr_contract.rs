//! Real Windows OS contract test for `WinRtOcrAdapter` (`Windows.Media.Ocr`)
//! and `Win32ClipboardAdapter::read_image` round-trip.

#![cfg(windows)]

use skyfsnap_application::ports::capture::ClipboardPort;
use skyfsnap_application::ports::utilities::OcrEnginePort;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_infra_win::clipboard::Win32ClipboardAdapter;
use skyfsnap_infra_win::ocr_winrt::WinRtOcrAdapter;

#[test]
fn winrt_ocr_engine_initializes_and_processes_bitmap_cleanly() {
    let white = PixelBuffer::from_bgra(200, 80, 200 * 4, vec![255u8; 200 * 80 * 4]).expect("buf");
    match WinRtOcrAdapter::new().recognize_text(&white) {
        Ok(rec) => {
            assert!(rec.full_text.trim().is_empty());
            assert!(rec.words.is_empty());
        }
        Err(e) if std::env::var_os("CI").is_some() => {
            eprintln!("Skipping WinRT OCR assertion on headless CI runner without OCR pack: {e}");
        }
        Err(e) => panic!("Windows.Media.Ocr must initialize and run offline: {e}"),
    }
}

#[test]
fn clipboard_image_write_and_read_roundtrip_preserves_dimensions_and_pixels() {
    let mut data = vec![0u8; 4 * 4 * 4];
    for (i, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        px[0] = (i * 15) as u8;
        px[1] = 120;
        px[2] = 240;
        px[3] = 255;
    }
    let src = PixelBuffer::from_bgra(4, 4, 16, data).expect("src");
    let clip = Win32ClipboardAdapter::new();
    clip.write_image(&src, None).expect("write_image");

    let read_back = clip
        .read_image()
        .expect("read_image")
        .expect("clipboard should contain DIB image");
    assert_eq!(read_back.width(), 4);
    assert_eq!(read_back.height(), 4);
    assert_eq!(read_back.pixel_at(0, 0), src.pixel_at(0, 0));
    assert_eq!(read_back.pixel_at(3, 3), src.pixel_at(3, 3));
}
