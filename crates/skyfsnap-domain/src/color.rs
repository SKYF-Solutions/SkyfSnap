//! Color value objects used by the pixel magnifier, color picker, and vector annotations.

use crate::error::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ColorRgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Format as uppercase `#RRGGBB` (standard for color picker copy).
    pub fn to_hex_rgb(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Format as `rgb(r, g, b)`.
    pub fn to_rgb_css(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    pub fn from_hex(input: &str) -> Result<Self, DomainError> {
        let s = input.trim().trim_start_matches('#');
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16)
                    .map_err(|_| DomainError::InvalidColorHex(input.to_string()))?;
                let g = u8::from_str_radix(&s[2..4], 16)
                    .map_err(|_| DomainError::InvalidColorHex(input.to_string()))?;
                let b = u8::from_str_radix(&s[4..6], 16)
                    .map_err(|_| DomainError::InvalidColorHex(input.to_string()))?;
                Ok(Self::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16)
                    .map_err(|_| DomainError::InvalidColorHex(input.to_string()))?;
                let g = u8::from_str_radix(&s[2..4], 16)
                    .map_err(|_| DomainError::InvalidColorHex(input.to_string()))?;
                let b = u8::from_str_radix(&s[4..6], 16)
                    .map_err(|_| DomainError::InvalidColorHex(input.to_string()))?;
                let a = u8::from_str_radix(&s[6..8], 16)
                    .map_err(|_| DomainError::InvalidColorHex(input.to_string()))?;
                Ok(Self::new(r, g, b, a))
            }
            _ => Err(DomainError::InvalidColorHex(input.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_css_formatting() {
        let c = ColorRgba::from_hex("#1e90ff").expect("valid hex");
        assert_eq!(c, ColorRgba::rgb(30, 144, 255));
        assert_eq!(c.to_hex_rgb(), "#1E90FF");
        assert_eq!(c.to_rgb_css(), "rgb(30, 144, 255)");
    }

    #[test]
    fn reject_malformed_hex() {
        assert!(ColorRgba::from_hex("#ZZZZZZ").is_err());
        assert!(ColorRgba::from_hex("#123").is_err());
    }
}
