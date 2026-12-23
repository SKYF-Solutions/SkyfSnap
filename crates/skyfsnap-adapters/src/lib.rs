//! Layer 3 (Interface Adapters): Pure Rust cross-platform adapters for CLI, config INI,
//! storage, clock, image codecs, vector rasterization, QR decoding, and scrolling capture stitching.

#![forbid(unsafe_code)]

pub mod beautifier;
pub mod cli;
pub mod clock;
pub mod config_ini;
pub mod fs_storage;
pub mod gif_codec;
pub mod history_store;
pub mod image_codec;
pub mod post_hook;
pub mod qr_decoder;
pub mod rasterizer;
pub mod stitcher;
