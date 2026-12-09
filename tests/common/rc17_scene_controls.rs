#![allow(dead_code)]
//! RC17 W0 — the TWO shared source-detail *scene controls* (GOD, Operation INTEGRATED MINERVA,
//! `handoffs/rc17/VISUAL.md` "Executed source-detail control").
//!
//! These are measurement controls, not themselves a test. VISUAL.md's localization argument needs
//! a pair that a fidelity path must *distinguish* (the FINE control) and a pair it must always
//! preserve (the COARSE positive control). Used together they prove a fidelity fixture actually
//! *detects* detail loss instead of green-lighting every path (the #143 calibration discipline:
//! "prove diagnostics detect the defect rather than green-light all configurations").
//!
//! Shared via `#[path = "common/rc17_scene_controls.rs"] mod controls;` — it lives under
//! `tests/common/`, so cargo never builds it as its own test target. It references only
//! `gibson::raster`, so it compiles against real `d249f17` types.
//!
//! Numbers echo VISUAL.md's own executed probe (two 384×672 masters; the FINE pair differs at
//! ~3,456 scattered pixels; the COARSE control changes solid blocks that survive every legacy
//! tier). The exact diff counts are *returned measured*, never asserted blind.

use gibson::raster::RgbaRaster;
use std::sync::Arc;

/// The approved master body dimensions (portrait, aspect 384:672 = 4:7).
pub const MASTER_W: u16 = 384;
pub const MASTER_H: u16 = 672;

/// A deterministic opaque gradient base. Content is irrelevant except that it is smooth, so the
/// FINE perturbations below are faint relative to it and the COARSE block is high-contrast.
fn base() -> RgbaRaster {
    let (w, h) = (MASTER_W, MASTER_H);
    let mut px = Vec::with_capacity(usize::from(w) * usize::from(h));
    for y in 0..h {
        for x in 0..w {
            px.push([(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8, 255]);
        }
    }
    RgbaRaster::from_pixels(w, h, px).expect("valid control master")
}

/// The exact number of pixels at which two equal-sized rasters differ — the authoritative,
/// *measured* diff count the controls return (never a blind constant).
pub fn diff_count(a: &RgbaRaster, b: &RgbaRaster) -> u32 {
    assert_eq!(
        (a.width(), a.height()),
        (b.width(), b.height()),
        "diff_count needs equal dimensions"
    );
    let mut n = 0u32;
    for y in 0..i32::from(a.height()) {
        for x in 0..i32::from(a.width()) {
            if a.get(x, y) != b.get(x, y) {
                n += 1;
            }
        }
    }
    n
}

/// Byte-identity of two rasters (dimensions and every pixel).
pub fn bytes_eq(a: &RgbaRaster, b: &RgbaRaster) -> bool {
    a.width() == b.width() && a.height() == b.height() && a.pixels() == b.pixels()
}

/// The largest absolute per-channel difference between two equal-sized rasters (0 = identical).
/// This is the attenuation metric the #143 calibration reads: a path that preserves a difference
/// keeps a large delta; a path that averages it away drives the delta toward the noise floor.
pub fn max_channel_delta(a: &RgbaRaster, b: &RgbaRaster) -> u32 {
    assert_eq!(
        (a.width(), a.height()),
        (b.width(), b.height()),
        "max_channel_delta needs equal dimensions"
    );
    let mut m = 0u32;
    for y in 0..i32::from(a.height()) {
        for x in 0..i32::from(a.width()) {
            let (pa, pb) = (a.get(x, y).unwrap(), b.get(x, y).unwrap());
            for c in 0..4 {
                m = m.max(u32::from(pa[c].abs_diff(pb[c])));
            }
        }
    }
    m
}

/// The FINE control: two 384×672 masters differing only in faint, scattered single-pixel
/// perturbations (±1 LSB in one channel). This is the *fine source detail* a native/high-fidelity
/// path must preserve and that an area-downscale to a small legacy tier is expected to average
/// away. Returns `(A, B, measured_diff_count)`.
pub fn fine_pair() -> (Arc<RgbaRaster>, Arc<RgbaRaster>, u32) {
    let a = base();
    let mut b = base();
    // Scatter faint perturbations on a coprime-ish stride so they spread across the whole field.
    let (mut x, mut y) = (7i32, 11i32);
    for _ in 0..3456 {
        let p = b.get(x, y).expect("in bounds");
        b.set(x, y, [p[0], p[1], p[2].wrapping_add(1), p[3]]);
        x = (x + 37) % i32::from(MASTER_W);
        y = (y + 53) % i32::from(MASTER_H);
    }
    let d = diff_count(&a, &b);
    (Arc::new(a), Arc::new(b), d)
}

/// The COARSE positive control: two 384×672 masters differing in one solid, high-contrast block
/// large enough to survive an area-downscale to every legacy body tier. If a fidelity fixture ever
/// fails to distinguish THIS pair, the fixture itself is blind. Returns `(A, B, measured_diff_count)`.
pub fn coarse_pair() -> (Arc<RgbaRaster>, Arc<RgbaRaster>, u32) {
    let a = base();
    let mut b = base();
    for y in 100..180i32 {
        for x in 120..260i32 {
            b.set(x, y, [255, 0, 255, 255]);
        }
    }
    let d = diff_count(&a, &b);
    (Arc::new(a), Arc::new(b), d)
}
