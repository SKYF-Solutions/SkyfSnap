//! Use Case: Offline OCR (`Windows.Media.Ocr` / macOS Vision), 1-Click Smart Redact (PII/Secret auto-blur),
//! and Pure-Rust QR Code scanning.

use skyfsnap_domain::image::{OverlaySelection, PixelBuffer};
use skyfsnap_domain::pii::{detect_sensitive_regions, SensitiveRegion};

use crate::error::AppResult;
use crate::ports::capture::{ClipboardPort, OverlayUiPort, ScreenCapturePort, WindowDetectorPort};
use crate::ports::system::MemoryTrimmerPort;
use crate::ports::utilities::{OcrEnginePort, QrDecoderPort};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OcrRegionOutcome {
    Extracted {
        text: String,
        word_count: usize,
        qr_codes: Vec<String>,
    },
    Empty,
    Cancelled,
}

pub struct RunOcrUseCase<'a, Cap, Win, Ui, Ocr, Qr, Clip, Mem>
where
    Cap: ScreenCapturePort,
    Win: WindowDetectorPort,
    Ui: OverlayUiPort,
    Ocr: OcrEnginePort,
    Qr: QrDecoderPort,
    Clip: ClipboardPort,
    Mem: MemoryTrimmerPort,
{
    capturer: &'a Cap,
    window_detector: &'a Win,
    overlay: &'a Ui,
    ocr: &'a Ocr,
    qr: &'a Qr,
    clipboard: &'a Clip,
    memory_trimmer: &'a Mem,
}

impl<'a, Cap, Win, Ui, Ocr, Qr, Clip, Mem> RunOcrUseCase<'a, Cap, Win, Ui, Ocr, Qr, Clip, Mem>
where
    Cap: ScreenCapturePort,
    Win: WindowDetectorPort,
    Ui: OverlayUiPort,
    Ocr: OcrEnginePort,
    Qr: QrDecoderPort,
    Clip: ClipboardPort,
    Mem: MemoryTrimmerPort,
{
    pub fn new(
        capturer: &'a Cap,
        window_detector: &'a Win,
        overlay: &'a Ui,
        ocr: &'a Ocr,
        qr: &'a Qr,
        clipboard: &'a Clip,
        memory_trimmer: &'a Mem,
    ) -> Self {
        Self {
            capturer,
            window_detector,
            overlay,
            ocr,
            qr,
            clipboard,
            memory_trimmer,
        }
    }

    /// Interactive OCR / QR region capture: freezes screen, lets user drag a region, runs offline
    /// OCR (and QR detection if present), copies extracted text to clipboard, and trims RAM.
    pub fn execute_interactive(&self) -> AppResult<OcrRegionOutcome> {
        let res = self.run_interactive_inner();
        self.memory_trimmer.trim_working_set();
        res
    }

    /// Run offline OCR + QR detection directly on an already-cropped image (Unified PrintScreen Mode Bar).
    pub fn execute_for_image(&self, cropped: &PixelBuffer) -> AppResult<OcrRegionOutcome> {
        let res = self.run_on_image(cropped);
        self.memory_trimmer.trim_working_set();
        res
    }

    fn run_interactive_inner(&self) -> AppResult<OcrRegionOutcome> {
        let desktop = self.capturer.capture_virtual_desktop()?;
        let windows = self
            .window_detector
            .list_visible_windows()
            .unwrap_or_default();
        let selection = self.overlay.select_region(&desktop, &windows, true)?;

        let rect = match selection {
            OverlaySelection::CopyRegion(r)
            | OverlaySelection::SaveRegion(r)
            | OverlaySelection::OcrRegion(r) => r,
            _ => {
                return Ok(OcrRegionOutcome::Cancelled);
            }
        };

        let cropped = desktop.crop_screen_rect(rect)?;
        drop(desktop);

        self.run_on_image(&cropped)
    }

    fn run_on_image(&self, cropped: &PixelBuffer) -> AppResult<OcrRegionOutcome> {
        let qr_codes = self.qr.decode_qr_codes(cropped).unwrap_or_default();
        let rec = self.ocr.recognize_text(cropped)?;
        let trimmed = rec.full_text.trim();

        if !trimmed.is_empty() {
            self.clipboard.write_text(trimmed)?;
            Ok(OcrRegionOutcome::Extracted {
                text: trimmed.to_string(),
                word_count: rec.words.len(),
                qr_codes,
            })
        } else if let Some(first_qr) = qr_codes.first() {
            self.clipboard.write_text(first_qr)?;
            Ok(OcrRegionOutcome::Extracted {
                text: first_qr.clone(),
                word_count: 0,
                qr_codes,
            })
        } else {
            Ok(OcrRegionOutcome::Empty)
        }
    }

    /// 1-Click Smart Redact: runs offline OCR on an image and returns all detected PII/secret
    /// bounding boxes ready to be stamped as undoable `AnnotationShape::Blur` boxes.
    pub fn detect_smart_redact_boxes(
        &self,
        image: &PixelBuffer,
    ) -> AppResult<Vec<SensitiveRegion>> {
        let rec = self.ocr.recognize_text(image)?;
        Ok(detect_sensitive_regions(
            &rec.words,
            image.width(),
            image.height(),
        ))
    }

    /// Scans an image for QR codes and copies the first payload to the clipboard if found.
    pub fn scan_qr_and_copy(&self, image: &PixelBuffer) -> AppResult<Vec<String>> {
        let codes = self.qr.decode_qr_codes(image)?;
        if let Some(first) = codes.first() {
            self.clipboard.write_text(first)?;
        }
        Ok(codes)
    }
}
