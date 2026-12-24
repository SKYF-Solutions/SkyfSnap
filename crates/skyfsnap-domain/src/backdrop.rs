//! Mesh-gradient colours behind a Showcase screenshot.
//!
//! The exporter and every on-screen preview read the same table, so what the user picks is exactly
//! what lands in the image.

use std::sync::OnceLock;

/// Colour nodes per side of a mesh table.
pub const MESH_SIZE: usize = 96;

/// One soft pool of colour, positioned in backdrop space (`0..1` on both axes).
pub(crate) struct Glow {
    pub at: (f32, f32),
    pub rgb: u32,
    /// How far the colour reaches before its neighbours take over.
    pub reach: f32,
}

pub(crate) const fn glow(x: f32, y: f32, rgb: u32, reach: f32) -> Glow {
    Glow {
        at: (x, y),
        rgb,
        reach,
    }
}

/// Smooth colour field stretched over the whole backdrop.
pub struct Mesh {
    /// Row-major sRGB nodes, each channel `0..=255`.
    nodes: Vec<[f32; 3]>,
}

impl Mesh {
    pub(crate) fn cached(slot: &'static OnceLock<Self>, glows: &[Glow]) -> &'static Self {
        slot.get_or_init(|| Self::build(glows))
    }

    fn build(glows: &[Glow]) -> Self {
        let labs: Vec<[f32; 3]> = glows.iter().map(|g| to_oklab(g.rgb)).collect();
        let axis = |i: usize| (i as f32 + 0.5) / MESH_SIZE as f32;
        let mut nodes = Vec::with_capacity(MESH_SIZE * MESH_SIZE);
        for y in 0..MESH_SIZE {
            for x in 0..MESH_SIZE {
                let (u, v) = (axis(x), axis(y));
                let mut sum = [0.0_f32; 3];
                let mut total = 0.0_f32;
                for (g, lab) in glows.iter().zip(&labs) {
                    let d2 = (u - g.at.0).powi(2) + (v - g.at.1).powi(2);
                    let w = (-d2 / (2.0 * g.reach * g.reach)).exp() + 1e-6;
                    total += w;
                    for (s, c) in sum.iter_mut().zip(lab) {
                        *s += c * w;
                    }
                }
                nodes.push(from_oklab(sum.map(|s| s / total)));
            }
        }
        Self { nodes }
    }

    /// Colour at `(u, v)`, both `0..=1`, as sRGB channels in `0..=255`.
    pub fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let last = (MESH_SIZE - 1) as f32;
        let x = (u * MESH_SIZE as f32 - 0.5).clamp(0.0, last);
        let y = (v * MESH_SIZE as f32 - 0.5).clamp(0.0, last);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(MESH_SIZE - 1), (y0 + 1).min(MESH_SIZE - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.nodes[y * MESH_SIZE + x];
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            top + (bottom - top) * fy
        })
    }

    /// Opaque BGRA texture of the nodes, `MESH_SIZE` pixels per side.
    pub fn bgra(&self) -> Vec<u8> {
        self.nodes
            .iter()
            .flat_map(|&[r, g, b]| [b.round() as u8, g.round() as u8, r.round() as u8, 255])
            .collect()
    }
}

// Blending in OKLab keeps the transition between two vivid hues vivid instead of grey.

fn to_oklab(rgb: u32) -> [f32; 3] {
    let lin = |shift: u32| {
        let c = ((rgb >> shift) & 0xFF) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(16), lin(8), lin(0));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_4 * s_,
        -0.004_196_086 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
    .map(|c| {
        let c = c.clamp(0.0, 1.0);
        let c = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        c * 255.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_roundtrip_keeps_colours() {
        for rgb in [0x000000, 0xFFFFFF, 0x7C5CFF, 0xFF8A5B, 0x0E1430] {
            let out = from_oklab(to_oklab(rgb));
            for (i, c) in out.into_iter().enumerate() {
                let want = ((rgb >> (16 - 8 * i)) & 0xFF) as f32;
                assert!((c - want).abs() < 0.6, "{rgb:06X} channel {i}: {c}");
            }
        }
    }

    #[test]
    fn mesh_is_near_each_glow_colour_and_smooth() {
        let mesh = Mesh::build(&[glow(0.0, 0.0, 0xFF0000, 0.3), glow(1.0, 1.0, 0x0000FF, 0.3)]);
        assert!(mesh.sample(0.0, 0.0)[0] > 240.0);
        assert!(mesh.sample(1.0, 1.0)[2] > 240.0);
        let mut prev = mesh.sample(0.0, 0.0);
        for i in 1..=1000 {
            let t = i as f32 / 1000.0;
            let c = mesh.sample(t, t);
            assert!(c.iter().zip(prev).all(|(a, b)| (a - b).abs() < 3.0));
            prev = c;
        }
        assert_eq!(mesh.bgra().len(), MESH_SIZE * MESH_SIZE * 4);
    }
}
