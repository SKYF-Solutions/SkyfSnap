//! Offline text recognition: `Windows.Media.Ocr` for the languages it knows, and `skyfsnap-ocr` for
//! Vietnamese, which Windows has never offered.
//!
//! Returns both the text, line by line, and the pixel box of every word (`OcrWordBox`) for auto
//! redact in the editor.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::{OcrEnginePort, OcrRecognition};
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::pii::OcrWordBox;
use skyfsnap_ocr::Line;
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::Com::CoIncrementMTAUsage;

#[derive(Default)]
pub struct WinRtOcrAdapter;

impl WinRtOcrAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl OcrEnginePort for WinRtOcrAdapter {
    fn recognize_text(&self, image: &PixelBuffer) -> AppResult<OcrRecognition> {
        let ours = recognize_vietnamese(image);
        if is_vietnamese(&ours) {
            return Ok(to_recognition(ours));
        }
        // Windows is better at other languages, but may have no language pack, refuse the size of
        // the picture, or see nothing in a single short line.
        match recognize_with_windows(image) {
            Ok(found) if !found.full_text.trim().is_empty() => Ok(found),
            _ => Ok(to_recognition(ours)),
        }
    }
}

fn recognize_vietnamese(image: &PixelBuffer) -> Vec<Line> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut luma = Vec::with_capacity(w * h);
    for row in image.bgra_bytes().chunks(image.stride() as usize).take(h) {
        luma.extend(row[..w * 4].as_chunks::<4>().0.iter().map(|&[b, g, r, _]| {
            ((77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b)) >> 8) as u8
        }));
    }
    skyfsnap_ocr::read_text(&luma, w, h)
}

/// Whether enough words carry letters that only Vietnamese uses.
fn is_vietnamese(lines: &[Line]) -> bool {
    let words = lines
        .iter()
        .filter(|l| l.confidence > 0.9)
        .flat_map(|l| &l.words)
        .filter(|w| w.text.chars().filter(|c| c.is_alphabetic()).count() >= 2);
    let (mut all, mut vietnamese) = (0, 0);
    for word in words {
        all += 1;
        vietnamese += usize::from(word.text.chars().any(is_vietnamese_letter));
    }
    vietnamese > 0 && vietnamese * 12 >= all
}

fn is_vietnamese_letter(c: char) -> bool {
    matches!(c, 'ă' | 'Ă' | 'đ' | 'Đ' | 'ơ' | 'Ơ' | 'ư' | 'Ư' | 'Ạ'..='ỹ')
}

fn to_recognition(lines: Vec<Line>) -> OcrRecognition {
    let text: Vec<String> = lines.iter().map(Line::text).collect();
    let words = lines.into_iter().flat_map(|l| l.words).map(|w| {
        let [left, top, right, bottom] = w.bounds;
        OcrWordBox {
            text: w.text,
            bounds: Rect::new(left as i32, top as i32, right - left, bottom - top),
        }
    });
    OcrRecognition {
        full_text: text.join("\n"),
        words: words.collect(),
    }
}

/// Keep the WinRT runtime loaded from the first use on. The `windows` crate caches pointers into
/// the OCR libraries, so letting Windows unload them would make the next call crash.
fn keep_winrt_loaded() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: No arguments; the returned cookie is kept for the life of the process.
        let _ = unsafe { CoIncrementMTAUsage() };
    });
}

fn recognize_with_windows(image: &PixelBuffer) -> AppResult<OcrRecognition> {
    let err = |msg: String| ApplicationError::Capture(format!("WinRT OCR: {msg}"));

    keep_winrt_loaded();

    // Pick best installed OCR language (user profile languages -> English).
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| {
            Language::CreateLanguage(&HSTRING::from("en-US"))
                .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
        })
        .map_err(|e| err(format!("no OCR language pack installed ({e})")))?;

    // Convert BGRA PixelBuffer into WinRT SoftwareBitmap via DataWriter -> IBuffer.
    let writer = DataWriter::new().map_err(|e| err(format!("DataWriter::new: {e}")))?;
    writer
        .WriteBytes(image.bgra_bytes())
        .map_err(|e| err(format!("WriteBytes: {e}")))?;
    let ibuf = writer
        .DetachBuffer()
        .map_err(|e| err(format!("DetachBuffer: {e}")))?;

    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &ibuf,
        BitmapPixelFormat::Bgra8,
        image.width() as i32,
        image.height() as i32,
    )
    .map_err(|e| err(format!("CreateCopyFromBuffer: {e}")))?;

    let async_op = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| err(format!("RecognizeAsync: {e}")))?;
    let ocr_result = async_op.get().map_err(|e| err(format!("get: {e}")))?;

    let lines = ocr_result.Lines().map_err(|e| err(format!("Lines: {e}")))?;
    let line_count = lines.Size().unwrap_or(0);

    let mut text_lines = Vec::with_capacity(line_count as usize);
    let mut word_boxes = Vec::new();

    for i in 0..line_count {
        let Ok(line) = lines.GetAt(i) else {
            continue;
        };
        if let Ok(line_text) = line.Text() {
            text_lines.push(line_text.to_string_lossy());
        }
        if let Ok(words) = line.Words() {
            let wc = words.Size().unwrap_or(0);
            for j in 0..wc {
                let Ok(word) = words.GetAt(j) else {
                    continue;
                };
                let Ok(wt) = word.Text() else {
                    continue;
                };
                let Ok(br) = word.BoundingRect() else {
                    continue;
                };
                let r = Rect::new(
                    br.X.floor() as i32,
                    br.Y.floor() as i32,
                    br.Width.ceil().max(1.0) as u32,
                    br.Height.ceil().max(1.0) as u32,
                );
                word_boxes.push(OcrWordBox {
                    text: wt.to_string_lossy(),
                    bounds: r,
                });
            }
        }
    }

    let full_text = if text_lines.is_empty() {
        ocr_result
            .Text()
            .map(|t| t.to_string_lossy())
            .unwrap_or_default()
    } else {
        text_lines.join("\n")
    };

    Ok(OcrRecognition {
        full_text,
        words: word_boxes,
    })
}
