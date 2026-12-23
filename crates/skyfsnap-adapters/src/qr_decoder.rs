//! Cross-platform pure-Rust QR Code decoder (`PureRustQrDecoder`) powered by `rqrr`.
//! Zero native C/C++ dependencies; adds only ~35 KB to the release binary.

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::utilities::QrDecoderPort;
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct PureRustQrDecoder;

impl PureRustQrDecoder {
    pub fn new() -> Self {
        Self
    }
}

impl QrDecoderPort for PureRustQrDecoder {
    fn decode_qr_codes(&self, image: &PixelBuffer) -> AppResult<Vec<String>> {
        let w = image.width() as usize;
        let h = image.height() as usize;
        let bgra = image.bgra_bytes();

        let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
            let idx = (y * w + x) * 4;
            let b = u32::from(bgra[idx]);
            let g = u32::from(bgra[idx + 1]);
            let r = u32::from(bgra[idx + 2]);
            // Standard BT.601 luma
            ((77 * r + 150 * g + 29 * b) >> 8) as u8
        });

        let grids = prepared.detect_grids();
        let mut results = Vec::new();
        for grid in grids {
            if let Ok((_meta, content)) = grid.decode() {
                if !content.is_empty() && !results.contains(&content) {
                    results.push(content);
                }
            }
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_image_returns_empty_qr_list_without_error() {
        let img = PixelBuffer::from_bgra(64, 64, 64 * 4, vec![255u8; 64 * 64 * 4]).expect("buf");
        let codes = PureRustQrDecoder::new().decode_qr_codes(&img).expect("ok");
        assert!(codes.is_empty());
    }
}
