//! Application-level error definitions.

use std::fmt;

use skyfsnap_domain::error::DomainError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationError {
    Domain(DomainError),
    ConfigIo(String),
    SingleInstance(String),
    TrayHost(String),
    AliasRegistry(String),
    Capture(String),
    Overlay(String),
    Clipboard(String),
    Encoding(String),
    Recording(String),
    Storage(String),
    NoLastRegion,
    Unsupported(String),
}

impl From<DomainError> for ApplicationError {
    fn from(value: DomainError) -> Self {
        Self::Domain(value)
    }
}

impl fmt::Display for ApplicationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Domain(err) => write!(f, "domain error: {err}"),
            Self::ConfigIo(msg) => write!(f, "config I/O error: {msg}"),
            Self::SingleInstance(msg) => write!(f, "single-instance error: {msg}"),
            Self::TrayHost(msg) => write!(f, "tray host error: {msg}"),
            Self::AliasRegistry(msg) => write!(f, "alias registry error: {msg}"),
            Self::Capture(msg) => write!(f, "screen capture error: {msg}"),
            Self::Overlay(msg) => write!(f, "overlay error: {msg}"),
            Self::Clipboard(msg) => write!(f, "clipboard error: {msg}"),
            Self::Encoding(msg) => write!(f, "image encoding error: {msg}"),
            Self::Recording(msg) => write!(f, "video recording error: {msg}"),
            Self::Storage(msg) => write!(f, "storage error: {msg}"),
            Self::NoLastRegion => write!(f, "no previous capture region recorded yet"),
            Self::Unsupported(msg) => write!(f, "unsupported operation: {msg}"),
        }
    }
}

impl std::error::Error for ApplicationError {}

pub type AppResult<T> = Result<T, ApplicationError>;
