//! Pure-Rust SDF Showcase Background Beautifier (`ImageBeautifierPort`).
//!
//! Supports mesh-gradient backdrops with anti-aliased rounded outer corners
//! (transparent PNG corners) AND a pure `Transparent` mode (rounded screenshot + soft 3D drop shadow
//! on a fully transparent canvas). Zero external dependencies, identical output on Windows & macOS.

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::capture::ImageBeautifierPort;
use skyfsnap_domain::beautifier::{BeautifierConfig, SHADOW_RGB};
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct PureRustImageBeautifier;

impl PureRustImageBeautifier {
    pub fn new() -> Self {
        Self
    }
}

impl ImageBeautifierPort for PureRustImageBeautifier {
    fn apply_beautifier(
        &self,
        image: &PixelBuffer,
        config: &BeautifierConfig,
    ) -> AppResult<PixelBuffer> {
        if !config.enabled {
            let radius = config.resolved_radius(image.width(), image.height());
            if radius <= 0.0 {
                return Ok(image.clone());
            }
            return apply_rounded_corners_only(image, radius);
        }

        let src_w = image.width();
        let src_h = image.height();
        let (pad_x, pad_y) = config.resolved_padding(src_w, src_h);
        let out_w = src_w + pad_x * 2;
        let out_h = src_h + pad_y * 2;
        let out_stride = out_w * 4;
        let mut out = vec![0u8; (out_stride as usize) * (out_h as usize)];

        let mesh = config.preset.mesh();
        let inner_radius = config.resolved_radius(src_w, src_h);
        let outer_radius = config.resolved_outer_radius(out_w, out_h);

        let pad_xf = pad_x as f32;
        let pad_yf = pad_y as f32;
        let cx = pad_xf + src_w as f32 * 0.5;
        let cy = pad_yf + src_h as f32 * 0.5;
        let hx = src_w as f32 * 0.5;
        let hy = src_h as f32 * 0.5;
        let out_hx = out_w as f32 * 0.5;
        let out_hy = out_h as f32 * 0.5;

        let shadows = config.shadow_layers(pad_y);

        let src_bytes = image.bgra_bytes();
        let src_stride = image.stride() as usize;

        for y in 0..out_h {
            let yf = y as f32 + 0.5;
            let row_offset = (y as usize) * (out_stride as usize);

            for x in 0..out_w {
                let xf = x as f32 + 0.5;
                let idx = row_offset + (x as usize) * 4;

                let card_sdf = rounded_box_sdf(xf - cx, yf - cy, hx, hy, inner_radius);
                // Shadows are hidden under the card itself.
                let lit = if card_sdf < -0.5 {
                    1.0
                } else {
                    shadows.iter().fold(1.0, |lit, s| {
                        let d =
                            rounded_box_sdf(xf - cx, yf - cy - s.offset_y, hx, hy, inner_radius);
                        lit * (1.0 - s.alpha_at(d))
                    })
                };

                // Backdrop color + alpha (shadow on a clear canvas, or shaded mesh gradient)
                let (bg_r, bg_g, bg_b, bg_a) = if let Some(mesh) = mesh {
                    let outer_sdf = rounded_box_sdf(xf - cx, yf - cy, out_hx, out_hy, outer_radius);
                    let outer_cov = (0.5 - outer_sdf).clamp(0.0, 1.0);
                    if outer_cov <= 0.0 {
                        continue; // `out` is already clear.
                    }
                    let [r, g, b] = mesh.sample(xf / out_w as f32, yf / out_h as f32);
                    // Ordered dither hides banding in slow gradients.
                    let d = DITHER[(y % 4) as usize][(x % 4) as usize];
                    let shade = |c: f32, tint: f32| c * lit + tint * (1.0 - lit) + d;
                    (
                        shade(r, SHADOW_RGB[0]),
                        shade(g, SHADOW_RGB[1]),
                        shade(b, SHADOW_RGB[2]),
                        outer_cov,
                    )
                } else {
                    // Only the shadow, as straight alpha
                    let [r, g, b] = SHADOW_RGB;
                    (r, g, b, 1.0 - lit)
                };

                // Anti-aliased inner screenshot card composite over backdrop
                if card_sdf < 0.75 {
                    let sx = (x as i32 - pad_x as i32).clamp(0, src_w as i32 - 1) as usize;
                    let sy = (y as i32 - pad_y as i32).clamp(0, src_h as i32 - 1) as usize;
                    let s_idx = sy * src_stride + sx * 4;
                    let mut fg_b = f32::from(src_bytes[s_idx]);
                    let mut fg_g = f32::from(src_bytes[s_idx + 1]);
                    let mut fg_r = f32::from(src_bytes[s_idx + 2]);

                    // Subtle clean 1px inner border highlight so light & dark cards look crisp
                    if card_sdf > -1.25 {
                        fg_r = fg_r * 0.90 + 255.0 * 0.10;
                        fg_g = fg_g * 0.90 + 255.0 * 0.10;
                        fg_b = fg_b * 0.90 + 255.0 * 0.10;
                    }

                    let fg_a = (0.5 - card_sdf).clamp(0.0, 1.0);
                    let out_a = fg_a + bg_a * (1.0 - fg_a);
                    if out_a > 0.0001 {
                        let inv_fg = 1.0 - fg_a;
                        let r = (fg_r * fg_a + bg_r * bg_a * inv_fg) / out_a;
                        let g = (fg_g * fg_a + bg_g * bg_a * inv_fg) / out_a;
                        let b = (fg_b * fg_a + bg_b * bg_a * inv_fg) / out_a;
                        out[idx] = b.round().clamp(0.0, 255.0) as u8;
                        out[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
                        out[idx + 2] = r.round().clamp(0.0, 255.0) as u8;
                        out[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                } else {
                    out[idx] = bg_b.round().clamp(0.0, 255.0) as u8;
                    out[idx + 1] = bg_g.round().clamp(0.0, 255.0) as u8;
                    out[idx + 2] = bg_r.round().clamp(0.0, 255.0) as u8;
                    out[idx + 3] = (bg_a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }

        Ok(PixelBuffer::from_bgra(out_w, out_h, out_stride, out)?)
    }
}

/// 4x4 Bayer matrix as offsets of less than half a colour step.
const DITHER: [[f32; 4]; 4] = {
    const fn d(v: u8) -> f32 {
        (v as f32 + 0.5) / 16.0 - 0.5
    }
    [
        [d(0), d(8), d(2), d(10)],
        [d(12), d(4), d(14), d(6)],
        [d(3), d(11), d(1), d(9)],
        [d(15), d(7), d(13), d(5)],
    ]
};

/// Apply smooth anti-aliased rounded corners directly to the screenshot with zero extra padding.
/// Outer corner pixels get `alpha = 0` (transparent in PNG) and clean white RGB fallback for legacy DIB apps.
fn apply_rounded_corners_only(image: &PixelBuffer, radius: f32) -> AppResult<PixelBuffer> {
    let w = image.width();
    let h = image.height();
    let stride = w * 4;
    let mut out = vec![0u8; (stride as usize) * (h as usize)];

    let src = image.bgra_bytes();
    let src_stride = image.stride() as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let hx = cx;
    let hy = cy;
    let r_ceil = (radius.ceil() as u32 + 2).min(w / 2).min(h / 2);

    for y in 0..h {
        let src_row = (y as usize) * src_stride;
        let dst_row = (y as usize) * (stride as usize);
        out[dst_row..dst_row + stride as usize]
            .copy_from_slice(&src[src_row..src_row + stride as usize]);

        // Only the 4 corner bands need SDF evaluation; interior rows are a pure memcpy.
        if y >= r_ceil && y < h.saturating_sub(r_ceil) {
            continue;
        }
        let yf = y as f32 + 0.5;
        for x in 0..w {
            if x >= r_ceil && x < w.saturating_sub(r_ceil) {
                continue;
            }
            let xf = x as f32 + 0.5;
            let sdf = rounded_box_sdf(xf - cx, yf - cy, hx, hy, radius);
            if sdf > -0.5 {
                let idx = dst_row + (x as usize) * 4;
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    out[idx] = 255;
                    out[idx + 1] = 255;
                    out[idx + 2] = 255;
                    out[idx + 3] = 0;
                } else {
                    out[idx + 3] = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    Ok(PixelBuffer::from_bgra(w, h, stride, out)?)
}

#[inline]
fn rounded_box_sdf(px: f32, py: f32, hx: f32, hy: f32, radius: f32) -> f32 {
    let qx = px.abs() - (hx - radius);
    let qy = py.abs() - (hy - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - radius
}

#[cfg(test)]
mod tests {
    use skyfsnap_domain::beautifier::BackgroundPreset;
    use skyfsnap_domain::color::ColorRgba;

    use super::*;

    #[test]
    fn mesh_backdrop_has_rounded_transparent_outer_corners_and_preserves_center() {
        let src = PixelBuffer::new_solid(80, 60, ColorRgba::rgb(20, 30, 50)).expect("solid");
        let cfg = BeautifierConfig {
            enabled: true,
            preset: BackgroundPreset::Mist,
            padding: 32,
            corner_radius: 12,
            outer_radius: 20,
            shadow: true,
        };

        let out = PureRustImageBeautifier::new()
            .apply_beautifier(&src, &cfg)
            .expect("beautify ok");

        assert_eq!(out.width(), 80 + 64);
        assert_eq!(out.height(), 60 + 64);

        // Extreme (0, 0) outer corner is clipped transparent by outer_radius
        let outer_corner = out.pixel_at(0, 0).expect("corner");
        assert_eq!(outer_corner.a, 0);

        // Top edge (middle x, y = 4) is the opaque mesh colour, clear of the shadow
        let edge = out.pixel_at(out.width() / 2, 4).expect("edge");
        let mesh = cfg.preset.mesh().expect("mesh");
        let want = mesh.sample(0.5, 4.5 / out.height() as f32);
        assert_eq!(edge.a, 255);
        for (got, want) in [edge.r, edge.g, edge.b].into_iter().zip(want) {
            assert!((f32::from(got) - want).abs() < 3.0, "{edge:?} vs {want}");
        }

        // Center pixel must match original screenshot exactly
        let center = out
            .pixel_at(out.width() / 2, out.height() / 2)
            .expect("center");
        assert_eq!(center, ColorRgba::rgb(20, 30, 50));
    }

    #[test]
    fn transparent_preset_leaves_outer_canvas_clear_with_soft_shadow() {
        let src = PixelBuffer::new_solid(80, 60, ColorRgba::rgb(240, 245, 250)).expect("solid");
        let cfg = BeautifierConfig {
            enabled: true,
            preset: BackgroundPreset::Transparent,
            padding: 32,
            corner_radius: 14,
            outer_radius: 20,
            shadow: true,
        };

        let out = PureRustImageBeautifier::new()
            .apply_beautifier(&src, &cfg)
            .expect("ok");

        // Top-left corner is fully transparent (alpha = 0)
        assert_eq!(out.pixel_at(0, 0).expect("corner").a, 0);
        // Directly beneath card bottom has soft translucent shadow (0 < alpha < 120)
        let under = out.pixel_at(out.width() / 2, 32 + 60 + 6).expect("shadow");
        assert!(under.a > 10 && under.a < 130, "got {under:?}");
        // Center is opaque screenshot
        assert_eq!(
            out.pixel_at(out.width() / 2, out.height() / 2)
                .expect("center"),
            ColorRgba::rgb(240, 245, 250)
        );
    }

    #[test]
    fn disabled_bg_keeps_exact_size_while_rounding_corners() {
        let src = PixelBuffer::new_solid(60, 40, ColorRgba::rgb(10, 20, 30)).expect("solid");
        let cfg = BeautifierConfig {
            enabled: false,
            corner_radius: 14,
            ..Default::default()
        };
        let out = PureRustImageBeautifier::new()
            .apply_beautifier(&src, &cfg)
            .expect("ok");
        assert_eq!(out.width(), 60);
        assert_eq!(out.height(), 40);
        assert_eq!(out.pixel_at(0, 0).expect("corner").a, 0);
        assert_eq!(
            out.pixel_at(30, 20).expect("center"),
            ColorRgba::rgb(10, 20, 30)
        );
    }

    #[test]
    fn disabled_bg_with_zero_radius_returns_image_unchanged() {
        let src = PixelBuffer::new_solid(20, 10, ColorRgba::rgb(1, 2, 3)).expect("solid");
        let cfg = BeautifierConfig {
            enabled: false,
            corner_radius: 0,
            ..Default::default()
        };
        let out = PureRustImageBeautifier::new()
            .apply_beautifier(&src, &cfg)
            .expect("ok");
        assert_eq!(out, src);
    }
}
