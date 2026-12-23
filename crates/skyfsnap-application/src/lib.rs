//! Layer 2 (Application): Use cases (interactors) and outbound port traits.
//! Depends exclusively on `skyfsnap-domain` and forbids unsafe code.

#![forbid(unsafe_code)]

pub mod error;
pub mod ports;
pub mod use_cases;
