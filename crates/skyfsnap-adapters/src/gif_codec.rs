//! Pure-Rust Adaptive-VFR animated GIF encoder (`GifEncoderPort`).
//! Coalesces static frames into longer delays and auto-downscales wide 4K crops (max 960px)
//! to keep chat-ready GIF files crisp and tiny.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::recording::{GifEncoderPort, GifFrame};
use skyfsnap_domain::image::PixelBuffer;

const MAX_GIF_WIDTH: u32 = 960;

#[derive(Default)]
pub struct PureRustGifEncoder;

impl PureRustGifEncoder {
    pub fn new() -> Self {
        Self
    }
}

impl GifEncoderPort for PureRustGifEncoder {
    fn encode_gif(&self, frames: &[GifFrame]) -> AppResult<Vec<u8>> {
        let first = frames.first().ok_or_else(|| {
            ApplicationError::Encoding("cannot encode GIF with zero frames".to_string())
        })?;

        let (out_w, out_h) = compute_gif_dimensions(first.image.width(), first.image.height());
        let mut out = Vec::with_capacity(64 * 1024);

        {
            let mut encoder = gif::Encoder::new(&mut out, out_w as u16, out_h as u16, &[])
                .map_err(|e| ApplicationError::Encoding(format!("GIF encoder init failed: {e}")))?;
            encoder
                .set_repeat(gif::Repeat::Infinite)
                .map_err(|e| ApplicationError::Encoding(format!("GIF repeat failed: {e}")))?;

            for gf in frames {
                let mut rgba = downscale_bgra_to_rgba(&gf.image, out_w, out_h);
                // Speed 12 balances good palette fidelity with fast encoding.
                let mut frame =
                    gif::Frame::from_rgba_speed(out_w as u16, out_h as u16, &mut rgba, 12);
                frame.delay = gf.delay_cs.max(2);
                encoder.write_frame(&frame).map_err(|e| {
                    ApplicationError::Encoding(format!("GIF write frame failed: {e}"))
                })?;
            }
        }

        Ok(out)
    }
}

fn compute_gif_dimensions(w: u32, h: u32) -> (u32, u32) {
    if w <= MAX_GIF_WIDTH {
        return (w.max(2), h.max(2));
    }
    let scale = MAX_GIF_WIDTH as f32 / w as f32;
    let nh = ((h as f32) * scale).round().max(2.0) as u32;
    (MAX_GIF_WIDTH, nh)
}

fn downscale_bgra_to_rgba(src: &PixelBuffer, dst_w: u32, dst_h: u32) -> Vec<u8> {
    if src.width() == dst_w && src.height() == dst_h {
        return src.to_rgba_tight();
    }
    let sw = src.width() as usize;
    let sh = src.height() as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let stride = src.stride() as usize;
    let bytes = src.bgra_bytes();
    let mut out = Vec::with_capacity(dw * dh * 4);

    for y in 0..dh {
        let sy = (y * sh / dh).min(sh - 1);
        let row_off = sy * stride;
        for x in 0..dw {
            let sx = (x * sw / dw).min(sw - 1);
            let idx = row_off + sx * 4;
            out.push(bytes[idx + 2]);
            out.push(bytes[idx + 1]);
            out.push(bytes[idx]);
            out.push(255);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use skyfsnap_domain::color::ColorRgba;

    use super::*;

    #[test]
    fn encodes_valid_multi_frame_gif89a() {
        let f1 = GifFrame {
            image: PixelBuffer::new_solid(64, 48, ColorRgba::rgb(240, 60, 120)).expect("f1"),
            delay_cs: 10,
        };
        let f2 = GifFrame {
            image: PixelBuffer::new_solid(64, 48, ColorRgba::rgb(40, 180, 240)).expect("f2"),
            delay_cs: 25,
        };
        let bytes = PureRustGifEncoder::new()
            .encode_gif(&[f1, f2])
            .expect("gif ok");
        assert!(bytes.starts_with(b"GIF89a"));
        assert!(bytes.len() > 64);
    }
}
