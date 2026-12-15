//! Optional platform services for apps built with Rune.
#![forbid(unsafe_code)]

#[cfg(feature = "tray")]
pub mod tray;

#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub mod web;

#[cfg(feature = "i18n")]
pub mod i18n;
