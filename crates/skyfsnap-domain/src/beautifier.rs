//! Showcase Background Beautifier domain configuration:
//! mesh-gradient backdrops, transparent shadow-only mode, even responsive padding, layered shadow
//! and outer/inner rounded corners.

use crate::i18n::tr;
use std::sync::OnceLock;

use crate::backdrop::{glow, Glow, Mesh};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackgroundPreset {
    /// Violet, pink and sky blue; the app's own accent colours.
    Aurora,
    /// Warm coral, rose and amber.
    Sunset,
    /// Deep blue rising into turquoise.
    Ocean,
    /// Barely-there pearl tints for documents and mail.
    Mist,
    /// Near-black indigo with a violet glow.
    Midnight,
    /// Fully transparent canvas (alpha = 0) keeping rounded screenshot + soft drop shadow.
    Transparent,
}

const AURORA: [Glow; 6] = [
    glow(0.00, 0.00, 0x6D5BFF, 0.34),
    glow(0.62, -0.05, 0xC77DFF, 0.30),
    glow(1.05, 0.35, 0xFF86C8, 0.34),
    glow(0.95, 1.05, 0xFF9DB4, 0.28),
    glow(0.55, 1.05, 0xA48BFF, 0.24),
    glow(0.10, 1.00, 0x4CB8FF, 0.38),
];
const SUNSET: [Glow; 5] = [
    glow(0.00, 0.00, 0xFFB45E, 0.34),
    glow(0.60, -0.05, 0xFF8466, 0.30),
    glow(1.05, 0.30, 0xFF5C8A, 0.34),
    glow(0.90, 1.05, 0xA84FD8, 0.32),
    glow(0.10, 1.00, 0xFF7A85, 0.36),
];
const OCEAN: [Glow; 5] = [
    glow(0.00, 0.00, 0x5FE3D3, 0.32),
    glow(0.60, -0.05, 0x2FB4E9, 0.32),
    glow(1.05, 0.30, 0x2C6BF2, 0.36),
    glow(0.90, 1.05, 0x3A3FC9, 0.32),
    glow(0.05, 1.00, 0x1D8FE0, 0.36),
];
const MIST: [Glow; 5] = [
    glow(0.00, 0.00, 0xE6E4FF, 0.34),
    glow(0.60, -0.05, 0xF6E6F6, 0.30),
    glow(1.05, 0.30, 0xFFE7DC, 0.34),
    glow(0.90, 1.05, 0xF1EDF9, 0.32),
    glow(0.05, 1.00, 0xD5EAFA, 0.36),
];
const MIDNIGHT: [Glow; 5] = [
    glow(0.00, 0.00, 0x3B2A86, 0.30),
    glow(0.60, -0.05, 0x191B45, 0.32),
    glow(1.05, 0.30, 0x101433, 0.34),
    glow(0.90, 1.05, 0x5A2B80, 0.28),
    glow(0.05, 1.00, 0x12305E, 0.36),
];

static MESHES: [OnceLock<Mesh>; 5] = [const { OnceLock::new() }; 5];

impl BackgroundPreset {
    pub const ALL: [Self; 6] = [
        Self::Aurora,
        Self::Sunset,
        Self::Ocean,
        Self::Mist,
        Self::Midnight,
        Self::Transparent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Aurora => "aurora",
            Self::Sunset => "sunset",
            Self::Ocean => "ocean",
            Self::Mist => "mist",
            Self::Midnight => "midnight",
            Self::Transparent => "transparent",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Aurora => tr("Cực quang", "Aurora"),
            Self::Sunset => tr("Hoàng hôn", "Sunset"),
            Self::Ocean => tr("Đại dương", "Ocean"),
            Self::Mist => tr("Sương mai", "Mist"),
            Self::Midnight => tr("Nửa đêm", "Midnight"),
            Self::Transparent => tr("Trong suốt", "Transparent"),
        }
    }

    /// Names written by earlier versions map to the closest current backdrop.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "aurora" | "pastel_lavender" | "violet_dream" | "lavender" | "purple" => {
                Some(Self::Aurora)
            }
            "sunset" | "pastel_rose" | "rose_pink" | "pink" | "pastel" | "vibrant_rose"
            | "rose" | "sunset_glow" => Some(Self::Sunset),
            "ocean" | "pastel_sky" | "ocean_cyan" | "sky" | "blue" | "pastel_mint"
            | "emerald_mint" | "mint" | "green" => Some(Self::Ocean),
            "mist" => Some(Self::Mist),
            "midnight" => Some(Self::Midnight),
            "transparent" | "clear" | "obsidian_dark" => Some(Self::Transparent),
            _ => None,
        }
    }

    pub const fn is_transparent(self) -> bool {
        matches!(self, Self::Transparent)
    }

    /// Backdrop colours, or `None` for the transparent canvas.
    pub fn mesh(self) -> Option<&'static Mesh> {
        let (slot, glows): (usize, &[Glow]) = match self {
            Self::Aurora => (0, &AURORA),
            Self::Sunset => (1, &SUNSET),
            Self::Ocean => (2, &OCEAN),
            Self::Mist => (3, &MIST),
            Self::Midnight => (4, &MIDNIGHT),
            Self::Transparent => return None,
        };
        Some(Mesh::cached(&MESHES[slot], glows))
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }
}

/// Deep indigo; neutral black turns bright backdrops grey.
pub const SHADOW_RGB: [f32; 3] = [22.0, 14.0, 52.0];

/// One soft blur under the screenshot card, in output pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayer {
    pub offset_y: f32,
    pub sigma: f32,
    pub alpha: f32,
}

impl ShadowLayer {
    /// Opacity at signed distance `d` from the shifted card outline.
    pub fn alpha_at(self, d: f32) -> f32 {
        // Logistic curve, within 1% of the profile a Gaussian blur gives a straight edge.
        self.alpha / (1.0 + (1.702 * d / self.sigma).exp())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeautifierConfig {
    pub enabled: bool,
    pub preset: BackgroundPreset,
    pub padding: u32,
    /// Rounded corner radius for the inner screenshot card.
    pub corner_radius: u32,
    /// Rounded corner radius for the outer showcase backdrop frame (transparent PNG corners).
    pub outer_radius: u32,
    pub shadow: bool,
}

impl Default for BeautifierConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: BackgroundPreset::Aurora,
            padding: 48,
            corner_radius: 14,
            outer_radius: 22,
            shadow: true,
        }
    }
}

impl BeautifierConfig {
    pub fn clamped_padding(self) -> u32 {
        self.padding.clamp(12, 160)
    }

    pub fn clamped_radius(self) -> u32 {
        self.corner_radius.clamp(0, 48)
    }

    pub fn clamped_outer_radius(self) -> u32 {
        self.outer_radius.clamp(0, 64)
    }

    /// Compute responsive `(pad_x, pad_y)`. Both sides are always equal, and scale with the
    /// screenshot so small crops and full 4K captures have balanced proportions.
    pub fn resolved_padding(self, img_w: u32, img_h: u32) -> (u32, u32) {
        let base = self.clamped_padding();
        let ratio = if base <= 32 {
            0.045_f32
        } else if base <= 56 {
            0.075_f32
        } else {
            0.110_f32
        };
        let size = (img_w as f32 * img_h as f32).sqrt();
        let pad = (size * ratio).round().max(base as f32).min(260.0) as u32;
        (pad, pad)
    }

    /// A wide ambient shadow that lifts the card, plus a tight one that anchors its edge.
    pub fn shadow_layers(self, pad: u32) -> [ShadowLayer; 2] {
        let pad = pad as f32;
        let strength = if self.shadow { 1.0 } else { 0.0 };
        [
            ShadowLayer {
                offset_y: pad * 0.22,
                sigma: (pad * 0.27).max(4.0),
                alpha: 0.46 * strength,
            },
            ShadowLayer {
                offset_y: pad * 0.03,
                sigma: (pad * 0.05).max(1.5),
                alpha: 0.24 * strength,
            },
        ]
    }

    /// Compute responsive corner radius for the screenshot card.
    pub fn resolved_radius(self, img_w: u32, img_h: u32) -> f32 {
        let min_side = img_w.min(img_h) as f32;
        let base = self.clamped_radius() as f32;
        if base <= 0.0 {
            return 0.0;
        }
        (min_side * 0.020).max(base).min(min_side * 0.12).min(32.0)
    }

    /// Compute responsive outer corner radius for the pastel showcase frame.
    pub fn resolved_outer_radius(self, out_w: u32, out_h: u32) -> f32 {
        let min_side = out_w.min(out_h) as f32;
        let base = self.clamped_outer_radius() as f32;
        if base <= 0.0 {
            return 0.0;
        }
        (min_side * 0.026).max(base).min(min_side * 0.14).min(42.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_roundtrip_and_cycle() {
        for preset in BackgroundPreset::ALL {
            assert_eq!(BackgroundPreset::parse(preset.as_str()), Some(preset));
        }
        assert_eq!(BackgroundPreset::Aurora.next(), BackgroundPreset::Sunset);
        assert_eq!(
            BackgroundPreset::Transparent.next(),
            BackgroundPreset::Aurora
        );
    }

    #[test]
    fn presets_saved_by_older_versions_still_load() {
        for (old, now) in [
            ("pastel_rose", BackgroundPreset::Sunset),
            ("vibrant_rose", BackgroundPreset::Sunset),
            ("pastel_sky", BackgroundPreset::Ocean),
            ("pastel_lavender", BackgroundPreset::Aurora),
            ("pastel_mint", BackgroundPreset::Ocean),
            ("transparent", BackgroundPreset::Transparent),
        ] {
            assert_eq!(BackgroundPreset::parse(old), Some(now));
        }
    }

    #[test]
    fn padding_is_even_and_scales_for_4k_captures() {
        let cfg = BeautifierConfig::default();
        assert_eq!(cfg.resolved_padding(200, 150), (48, 48));

        let (x, y) = cfg.resolved_padding(3840, 2160);
        assert_eq!(x, y);
        assert!(x > 180, "got {x}");
    }

    #[test]
    fn shadow_fades_out_before_the_backdrop_edge() {
        let cfg = BeautifierConfig::default();
        for pad in [28_u32, 72, 200] {
            for layer in cfg.shadow_layers(pad) {
                assert!(layer.alpha_at(pad as f32 - layer.offset_y) < 0.01);
            }
        }
    }
}
