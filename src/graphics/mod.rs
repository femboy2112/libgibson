//! Experimental pixel-image routes. Currently only the kitty graphics
//! Unicode-placeholder route, designed in `docs/design/v0.9-kitty-graphics-route.md`.
//!
//! The byte and `Surface` layer and the per-frame plan in `frame` are implemented; the
//! terminal `adapter` applies the per-box kitty-vs-cell decision to a lowered frame. The
//! renderer wiring (draining the adapter's bytes into the frame transaction) is in
//! `src/renderer.rs`; a session owns the adapter.

pub mod adapter;
pub mod frame;
pub mod kitty;
mod kitty_diacritics;
pub mod metrics;
