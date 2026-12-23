//! Domain-level error definitions.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    InvalidHotkey(String),
    DuplicateHotkey(String),
    InvalidFilenameTemplate(String),
    InvalidDpiScale(u32),
    InvalidColorHex(String),
    InvalidImageDimensions { width: u32, height: u32 },
    InvalidPixelBufferLength { expected: usize, actual: usize },
    EmptyCaptureRegion,
    InvalidRecordingTransition,
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHotkey(s) => write!(f, "invalid hotkey specification: '{s}'"),
            Self::DuplicateHotkey(s) => write!(f, "duplicate hotkey binding: '{s}'"),
            Self::InvalidFilenameTemplate(s) => write!(f, "invalid filename template: '{s}'"),
            Self::InvalidDpiScale(v) => write!(f, "invalid DPI scale percentage: {v}"),
            Self::InvalidColorHex(s) => write!(f, "invalid hex color: '{s}'"),
            Self::InvalidImageDimensions { width, height } => {
                write!(f, "invalid image dimensions: {width}x{height}")
            }
            Self::InvalidPixelBufferLength { expected, actual } => {
                write!(
                    f,
                    "pixel buffer too small: expected at least {expected} bytes, got {actual}"
                )
            }
            Self::EmptyCaptureRegion => write!(f, "capture region is empty or out of bounds"),
            Self::InvalidRecordingTransition => write!(f, "invalid recording state transition"),
        }
    }
}

impl std::error::Error for DomainError {}
