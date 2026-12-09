//! RC17 — PENDING RED (not in the cargo test graph; references unlanded W1 API).
//!
//! Cause: "scene-depth sampling" / VISUAL.md delivery item 3 — "resolve the scene once and sample
//! per destination". At `d249f17` the stage is resolved ONCE at half-block resolution: the
//! underlay must be exactly `(cols, 2·rows)` pixels (`raster_plane::admit`), and the show-through
//! bake samples that underlay at `(cols, 2·rows)` regardless of `cell_px` (`adapter::bake_passthrough`
//! uses `fw = cols`, `fh = 2·rows`). So raising the window's pixel resolution preserves the
//! backdrop's blocks by design — a native portrait sits on a cell-resolution world. And
//! `Cover`/`PortraitCrop` silently realize as contain, with no readback field distinguishing
//! requested from realized.
//!
//! The W1 contract this RED pins (promote when the API lands):
//!   1. a destination sampler that takes the adapter's own pixel sample space and fills drawable
//!      pixels CONTINUOUSLY (not one underlay sample per cell across / two down);
//!   2. a half-block encoder that samples the SAME resolved scene at its own lower resolution
//!      (one scene, two destinations, no re-authoring);
//!   3. `PlacedImage` (or a successor readback) exposes `realized_fit`, `downgrade_reason`,
//!      `source_digest` and `fitted_content_rect`, so `Cover` requested ≠ contain realized is
//!      inspectable rather than silent.
//!
//! None of `DestinationSampler`, `PlacedImage::realized_fit`, `PlacedImage::source_digest`, or
//! `PlacedImage::fitted_content_rect` exists at `d249f17`. The guard below keeps this file honest
//! if anyone ever adds it to the graph before the API lands.

compile_error!(
    "rc17_pending/scene_depth_per_destination.rs is a W1 target: it references the not-yet-landed \
     per-destination sampler and PlacedImage::{realized_fit,downgrade_reason,source_digest,\
     fitted_content_rect}. Promote to tests/ (and delete this guard) once that API lands."
);

/*  Sketch of the intended RED→GREEN witness, in terms of the W1 API:

use gibson::graphics::adapter::{PlacedImage, TerminalGraphicsAdapter};
use gibson::graphics::metrics::PhysicalMetrics;
use gibson::{FitIntent, ImageKey};

#[path = "../common/rc17_scene_controls.rs"]
mod controls;
use controls::fine_pair;

#[test]
fn native_destination_preserves_fine_detail_the_half_block_destination_cannot() {
    // One resolved scene, two destinations:
    //   * a NATIVE (physical) sampler at e.g. 16×32 px/cell MUST preserve the fine-pair difference;
    //   * a HALF-BLOCK sampler of the SAME scene MAY average it away.
    // At d249f17 both collapse, because the backdrop is sampled at (cols, 2·rows) for every
    // destination — this is the RED.
    todo!("needs the W1 per-destination sampler");
}

#[test]
fn cover_and_portraitcrop_report_realized_fit_and_downgrade_reason() {
    // Request FitIntent::Cover; today it silently realizes as contain and the readback cannot
    // tell them apart. W1: placed.fit == Cover (requested) while placed.realized_fit == Contain
    // (realized) with placed.downgrade_reason == Some(_). This is the RED.
    todo!("needs PlacedImage::{realized_fit, downgrade_reason}");
}
*/
