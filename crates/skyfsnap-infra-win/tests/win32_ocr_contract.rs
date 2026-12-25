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

/// Draw lines of text the way Windows programs do.
fn draw(lines: &[&str], height: i32, dark: bool) -> PixelBuffer {
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::*;
    let (w, h) = (height * 30, lines.len() as i32 * height * 2);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let (ink, paper) = if dark {
        (0xE8E8E8, 0x201E1E)
    } else {
        (0x202020, 0xFFFFFF)
    };
    // SAFETY: Plain GDI drawing into a memory bitmap that lives until the copy at the end.
    let mut bgra = unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("dib");
        SelectObject(dc, bmp);
        let font = CreateFontW(
            -height,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            0,
            0,
            0,
            5,
            0,
            w!("Segoe UI"),
        );
        SelectObject(dc, font);
        let brush = CreateSolidBrush(COLORREF(paper));
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            },
            brush,
        );
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(ink));
        for (i, line) in lines.iter().enumerate() {
            let text: Vec<u16> = line.encode_utf16().collect();
            let _ = TextOutW(dc, height, i as i32 * height * 2 + height / 4, &text);
        }
        let _ = GdiFlush();
        let out = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec();
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bmp);
        let _ = DeleteObject(font);
        let _ = DeleteObject(brush);
        out
    };
    bgra.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|px| px[3] = 255);
    PixelBuffer::from_bgra(w as u32, h as u32, w as u32 * 4, bgra).expect("buf")
}

#[test]
fn reads_vietnamese_with_all_its_accents() {
    let lines = [
        "Cộng hòa xã hội chủ nghĩa Việt Nam",
        "Đường Trần Hưng Đạo, phường Phạm Ngũ Lão",
        "Lỗi kết nối! Vui lòng kiểm tra lại mạng.",
    ];
    for (height, dark) in [(16, false), (20, true), (32, false)] {
        let image = draw(&lines, height, dark);
        let rec = WinRtOcrAdapter::new().recognize_text(&image).expect("ocr");
        assert_eq!(rec.full_text, lines.join("\n"), "{height}px dark={dark}");
        assert_eq!(rec.words.len(), 8 + 8 + 9);
        for (i, word) in rec.words.iter().enumerate() {
            let b = word.bounds;
            assert!(b.right() <= image.width() as i32 && b.bottom() <= image.height() as i32);
            assert!(b.width > 0 && b.height as i32 >= height / 2, "word {i}");
        }
    }
}

#[test]
fn reads_text_of_other_languages_and_survives_odd_sizes() {
    let english = draw(
        &["Monday to Sunday, compared with the week before"],
        18,
        false,
    );
    let rec = WinRtOcrAdapter::new()
        .recognize_text(&english)
        .expect("ocr");
    assert_eq!(
        rec.full_text,
        "Monday to Sunday, compared with the week before"
    );
    for (w, h) in [(1, 1), (3, 200), (200, 3), (17, 9)] {
        let px = (0..w * h * 4).map(|i| (i * 37) as u8).collect();
        let tiny = PixelBuffer::from_bgra(w, h, w * 4, px).expect("buf");
        WinRtOcrAdapter::new()
            .recognize_text(&tiny)
            .expect("no error");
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
