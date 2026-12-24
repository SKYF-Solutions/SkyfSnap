//! Annotation tool kinds and curated high-contrast color palette.

use crate::color::ColorRgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolKind {
    /// Pick, move, resize or delete existing annotations.
    Select,
    Freehand,
    Highlighter,
    Arrow,
    Rectangle,
    Ellipse,
    Text,
    StepBadge,
    Blur,
    Spotlight,
}

impl ToolKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Freehand => "Pen",
            Self::Highlighter => "Highlight",
            Self::Arrow => "Arrow",
            Self::Rectangle => "Box",
            Self::Ellipse => "Circle",
            Self::Text => "Text",
            Self::StepBadge => "1-2-3",
            Self::Blur => "Blur",
            Self::Spotlight => "Spot",
        }
    }
}

/// Curated 6-color quick palette (Red, Yellow, Green, Cyan/Blue, Orange, White).
pub const PALETTE_COLORS: [ColorRgba; 6] = [
    ColorRgba::rgb(0xFF, 0x3B, 0x30), // Red
    ColorRgba::rgb(0xFF, 0xD6, 0x0A), // Yellow (ideal highlighter)
    ColorRgba::rgb(0x34, 0xC7, 0x59), // Green
    ColorRgba::rgb(0x00, 0xD4, 0xFF), // Cyan / Blue
    ColorRgba::rgb(0xFF, 0x95, 0x00), // Orange
    ColorRgba::rgb(0xFF, 0xFF, 0xFF), // White
];
