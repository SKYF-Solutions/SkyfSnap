//! Native Windows 10/11 Offline OCR Adapter (`WinRtOcrAdapter`) powered by `Windows.Media.Ocr`.
//!
//! - **0 KB model bloat**: uses the OS built-in neural OCR engine (supports Vietnamese + English).
//! - Returns both full line-preserved text AND exact pixel bounding boxes (`OcrWordBox`) for
//!   1-Click Smart Redact PII auto-blurring in `Win32PreviewEditor`.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::{OcrEnginePort, OcrRecognition};
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::pii::OcrWordBox;
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

#[derive(Default)]
pub struct WinRtOcrAdapter;

impl WinRtOcrAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl OcrEnginePort for WinRtOcrAdapter {
    fn recognize_text(&self, image: &PixelBuffer) -> AppResult<OcrRecognition> {
        let err = |msg: String| ApplicationError::Capture(format!("WinRT OCR: {msg}"));

        // SAFETY: Initializes WinRT MTA for this thread if not already initialized; balanced by guard.
        let ro_init = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        struct RoGuard(bool);
        impl Drop for RoGuard {
            fn drop(&mut self) {
                if self.0 {
                    // SAFETY: Balances `RoInitialize`.
                    unsafe { RoUninitialize() };
                }
            }
        }
        let _ro_guard = RoGuard(ro_init);

        // Pick best installed OCR language (user profile languages -> Vietnamese -> English).
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .or_else(|_| {
                Language::CreateLanguage(&HSTRING::from("vi"))
                    .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
            })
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
}
