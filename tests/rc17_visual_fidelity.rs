//! RC17 W0 — source-detail fidelity: where native detail loss localizes (GOD, Operation
//! INTEGRATED MINERVA; `handoffs/rc17/VISUAL.md` §"Executed source-detail control" and delivery
//! item 3; libgibson #146 gate 1 "reproduce a concrete fidelity limitation of ANSI HalfBlock on a
//! named fixture"). Headless, against the real `d249f17` raster path.
//!
//! This is the LANDED half of the "scene-depth / installed appearance" cause: it USES the two
//! shared scene controls to show that the legacy area-downscale path erases fine source detail
//! while a coarse control survives — i.e. the controls discriminate, so the fixture detects loss
//! rather than green-lighting everything. The *native per-destination* half (resolve the scene
//! once, sample it at a destination's own physical resolution so fine detail survives) needs W1
//! API that does not exist at `d249f17`; its RED is authored cargo-safe out of the test graph in
//! `tests/rc17_pending/scene_depth_per_destination.rs`.
//!
//! CONFIRMED under the granted heavy slot (2026-12-08, rustc 1.98.1): both tests GREEN.
//!
//! FINDING (W0): VISUAL.md's executed probe reports its real-importer masters go *byte-identical*
//! at every legacy tier (14×24…46×80). The run showed that a SYNTHETIC ±1-LSB fine control does
//! NOT fully byte-vanish at 14×24 — a faint residual survives the area-average. So the exact
//! byte-identity claim is a property of their specific masters, not of the downscale path in
//! general. The load-bearing, path-level invariant the two controls actually establish (and what
//! the #143 calibration needs) is: the legacy tier **attenuates fine detail to the noise floor
//! while preserving coarse detail strongly** — asserted below as a delta ratio, not exact identity.

use gibson::raster::downscale_area;

#[path = "common/rc17_scene_controls.rs"]
mod controls;
use controls::{bytes_eq, coarse_pair, fine_pair, max_channel_delta};

/// Control: the FINE pair genuinely differs at the source, so a later collapse is real loss, not
/// identical inputs.
#[test]
fn fine_detail_is_present_at_source() {
    let (a, b, d) = fine_pair();
    assert!(d > 0, "the fine control must actually differ at source");
    assert!(!bytes_eq(&a, &b), "the fine masters are not byte-identical");
}

/// Characterization: detail loss localizes to the legacy area-downscale tier. After a downscale to
/// the smallest legacy body tier (14×24), the FINE pair's difference is driven to the noise floor
/// while the COARSE control's difference survives strongly — the calibration that proves the
/// measurement is not blind (#143: detect the defect, don't green-light all).
#[test]
fn legacy_tier_downscale_attenuates_fine_detail_but_preserves_coarse() {
    let (fa, fb, _) = fine_pair();
    let (ca, cb, _) = coarse_pair();

    // The smallest legacy body tier VISUAL.md cites ("14×24 through 46×80").
    let (tw, th) = (14u16, 24u16);
    let fine_delta = max_channel_delta(&downscale_area(&fa, tw, th), &downscale_area(&fb, tw, th));
    let coarse_delta =
        max_channel_delta(&downscale_area(&ca, tw, th), &downscale_area(&cb, tw, th));

    // The coarse control survives strongly (a wide channel delta persists through the tier).
    assert!(
        coarse_delta >= 64,
        "the coarse control must survive the legacy tier (max channel delta {coarse_delta})",
    );
    // The fine control is attenuated to the noise floor — far below the coarse control.
    assert!(
        fine_delta <= 8 && coarse_delta >= 8 * fine_delta.max(1),
        "fine detail is attenuated far below coarse at the legacy tier \
         (fine delta {fine_delta} vs coarse delta {coarse_delta}) — loss localizes to the downscale path",
    );
}

/// Control sanity: the two controls are not accidentally identical at source (so the attenuation
/// above is real loss, not equal inputs). Uses `bytes_eq` on the coarse pair, which must differ.
#[test]
fn coarse_control_differs_at_source() {
    let (ca, cb, d) = coarse_pair();
    assert!(
        d > 0 && !bytes_eq(&ca, &cb),
        "the coarse control must differ at source"
    );
}
