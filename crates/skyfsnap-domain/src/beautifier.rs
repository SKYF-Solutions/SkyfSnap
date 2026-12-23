//! Showcase Background Beautifier domain configuration:
//! pastel & vibrant gradients, transparent shadow-only mode, responsive padding, and outer/inner rounded corners.

use crate::color::ColorRgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackgroundPreset {
    /// Soft, airy pastel rose gradient (default — looks great in Light Mode).
    PastelRose,
    /// Bold showcase rose-magenta gradient.
    VibrantRose,
    /// Soft sky-blue pastel gradient.
    PastelSky,
    /// Dreamy pastel lavender-lilac gradient.
    PastelLavender,
    /// Fresh pastel mint-emerald gradient.
    PastelMint,
    /// Fully transparent canvas (alpha = 0) keeping rounded screenshot + soft 3D drop shadow.
    Transparent,
}

impl BackgroundPreset {
    pub const ALL: [Self; 6] = [
        Self::PastelRose,
        Self::VibrantRose,
        Self::PastelSky,
        Self::PastelLavender,
        Self::PastelMint,
        Self::Transparent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::PastelRose => "pastel_rose",
            Self::VibrantRose => "vibrant_rose",
            Self::PastelSky => "pastel_sky",
            Self::PastelLavender => "pastel_lavender",
            Self::PastelMint => "pastel_mint",
            Self::Transparent => "transparent",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::PastelRose => "Hồng Pastel",
            Self::VibrantRose => "Hồng Đậm",
            Self::PastelSky => "Xanh Pastel",
            Self::PastelLavender => "Tím Pastel",
            Self::PastelMint => "Mint Pastel",
            Self::Transparent => "Trong suốt",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pastel_rose" | "rose_pink" | "pink" | "pastel" => Some(Self::PastelRose),
            "vibrant_rose" | "rose" | "sunset_glow" => Some(Self::VibrantRose),
            "pastel_sky" | "ocean_cyan" | "sky" | "blue" => Some(Self::PastelSky),
            "pastel_lavender" | "violet_dream" | "lavender" | "purple" => {
                Some(Self::PastelLavender)
            }
            "pastel_mint" | "emerald_mint" | "mint" | "green" => Some(Self::PastelMint),
            "transparent" | "clear" | "obsidian_dark" => Some(Self::Transparent),
            _ => None,
        }
    }

    pub const fn is_transparent(self) -> bool {
        matches!(self, Self::Transparent)
    }

    /// Top-left and bottom-right gradient stops (for `Transparent`, returns neutral preview tint).
    pub const fn gradient_stops(self) -> (ColorRgba, ColorRgba) {
        match self {
            Self::PastelRose => (
                ColorRgba::rgb(0xFF, 0xD6, 0xE8),
                ColorRgba::rgb(0xF8, 0xAF, 0xCE),
            ),
            Self::VibrantRose => (
                ColorRgba::rgb(0xE9, 0x1E, 0x6B),
                ColorRgba::rgb(0xD4, 0x14, 0x5A),
            ),
            Self::PastelSky => (
                ColorRgba::rgb(0xD8, 0xF1, 0xFF),
                ColorRgba::rgb(0xA6, 0xD8, 0xFF),
            ),
            Self::PastelLavender => (
                ColorRgba::rgb(0xEC, 0xDF, 0xFF),
                ColorRgba::rgb(0xCB, 0xB2, 0xFF),
            ),
            Self::PastelMint => (
                ColorRgba::rgb(0xD6, 0xF9, 0xEA),
                ColorRgba::rgb(0x9E, 0xE8, 0xC9),
            ),
            Self::Transparent => (
                ColorRgba::new(255, 255, 255, 0),
                ColorRgba::new(255, 255, 255, 0),
            ),
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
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
            preset: BackgroundPreset::PastelRose,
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

    /// Compute responsive `(pad_x, pad_y)` scaled to the screenshot dimensions so both small
    /// crops and full 4K captures have balanced showcase proportions.
    pub fn resolved_padding(self, img_w: u32, img_h: u32) -> (u32, u32) {
        let base = self.clamped_padding();
        let (rx, ry) = if base <= 32 {
            (0.065_f32, 0.045_f32)
        } else if base <= 56 {
            (0.105_f32, 0.070_f32)
        } else {
            (0.150_f32, 0.100_f32)
        };
        let pad_x = ((img_w as f32) * rx).round().max(base as f32).min(320.0) as u32;
        let pad_y = ((img_h as f32) * ry).round().max(base as f32).min(220.0) as u32;
        (pad_x, pad_y)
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
        assert_eq!(
            BackgroundPreset::PastelRose.next(),
            BackgroundPreset::VibrantRose
        );
        assert_eq!(
            BackgroundPreset::Transparent.next(),
            BackgroundPreset::PastelRose
        );
    }

    #[test]
    fn responsive_padding_scales_proportionally_for_4k_captures() {
        let cfg = BeautifierConfig::default();
        let (px_small, py_small) = cfg.resolved_padding(200, 150);
        assert_eq!((px_small, py_small), (48, 48));

        let (px_4k, py_4k) = cfg.resolved_padding(2000, 1300);
        assert!(px_4k >= 200 && py_4k >= 85, "got ({px_4k}, {py_4k})");
        assert!(px_4k > py_4k);
    }
}
