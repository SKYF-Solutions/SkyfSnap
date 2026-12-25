//! Layer 1 (Domain): Pure business entities, value objects, and invariants.
//! Zero external dependencies and strictly safe Rust.

#![forbid(unsafe_code)]

pub mod action;
pub mod annotation;
pub mod backdrop;
pub mod beautifier;
pub mod color;
pub mod error;
pub mod geometry;
pub mod hotkey;
pub mod i18n;
pub mod image;
pub mod pii;
pub mod pin;
pub mod recording;
pub mod release;
pub mod settings;

pub const APP_NAME: &str = "SkyfSnap";
pub const APP_ALIAS: &str = "ss";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_COPYRIGHT: &str = "Copyright © 2027 @skyf.vn";
