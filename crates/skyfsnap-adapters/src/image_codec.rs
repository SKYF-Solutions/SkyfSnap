//! Pure-Rust image encoder implementing `ImageEncoderPort` for PNG, WebP (lossless), and JPEG.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::ImageEncoderPort;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::settings::ImageFormat;

#[derive(Default)]
pub struct PureRustImageEncoder;

impl PureRustImageEncoder {
    pub fn new() -> Self {
        Self
    }
}

impl ImageEncoderPort for PureRustImageEncoder {
    fn encode(&self, image: &PixelBuffer, format: ImageFormat) -> AppResult<Vec<u8>> {
        match format {
            ImageFormat::Png => encode_png(image),
            ImageFormat::Webp => encode_webp(image),
            ImageFormat::Jpeg => encode_jpeg(image, 90),
        }
    }
}

fn encode_png(image: &PixelBuffer) -> AppResult<Vec<u8>> {
    let rgba = image.to_rgba_tight();
    let mut buf = Vec::with_capacity(rgba.len() / 2);
    {
        let mut encoder = png::Encoder::new(&mut buf, image.width(), image.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        // Fast compression keeps instant capture-to-clipboard latency well under 20ms.
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|e| ApplicationError::Encoding(format!("PNG header error: {e}")))?;
        writer
            .write_image_data(&rgba)
            .map_err(|e| ApplicationError::Encoding(format!("PNG write error: {e}")))?;
    }
    Ok(buf)
}

fn encode_webp(image: &PixelBuffer) -> AppResult<Vec<u8>> {
    let rgba = image.to_rgba_tight();
    let mut buf = Vec::with_capacity(rgba.len() / 3);
    let encoder = image_webp::WebPEncoder::new(&mut buf);
    encoder
        .encode(
            &rgba,
            image.width(),
            image.height(),
            image_webp::ColorType::Rgba8,
        )
        .map_err(|e| ApplicationError::Encoding(format!("WebP encode error: {e}")))?;
    Ok(buf)
}

fn encode_jpeg(image: &PixelBuffer, quality: u8) -> AppResult<Vec<u8>> {
    let rgb = image.to_rgb_tight();
    let mut buf = Vec::with_capacity(rgb.len() / 4);
    let encoder = jpeg_encoder::Encoder::new(&mut buf, quality);
    encoder
        .encode(
            &rgb,
            image.width() as u16,
            image.height() as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .map_err(|e| ApplicationError::Encoding(format!("JPEG encode error: {e}")))?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use skyfsnap_domain::color::ColorRgba;

    use super::*;

    #[test]
    fn encodes_valid_png_webp_and_jpeg_headers() {
        let img = PixelBuffer::new_solid(32, 24, ColorRgba::rgb(20, 160, 230)).expect("solid");
        let encoder = PureRustImageEncoder::new();

        let png = encoder.encode(&img, ImageFormat::Png).expect("png");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]));

        let webp = encoder.encode(&img, ImageFormat::Webp).expect("webp");
        assert!(webp.starts_with(b"RIFF"));
        assert_eq!(&webp[8..12], b"WEBP");

        let jpg = encoder.encode(&img, ImageFormat::Jpeg).expect("jpeg");
        assert!(jpg.starts_with(&[0xFF, 0xD8, 0xFF]));
    }
}
