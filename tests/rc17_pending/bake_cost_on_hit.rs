//! RC17 — PENDING RED (not in the cargo test graph; references unlanded W1 API).
//!
//! Cause: "qualify compositing and cost" / VISUAL.md delivery item 4 — "A terminal-side cache hit
//! can still pay a whole CPU bake before lookup." At `d249f17`, `adapter::adapt_tree` calls
//! `bake_passthrough` (a full per-pixel CPU bake of the whole reserved box) BEFORE `plan.place` →
//! `cache.ensure` does the residency lookup. So an unchanged, already-resident show-through body
//! re-bakes every frame even though nothing will be uploaded. This is invisible through the public
//! API today: `take_graphics()` correctly shows no transmit on a hit (no re-upload), but the wasted
//! bake is not counted anywhere.
//!
//! The W1 contract this RED pins (promote when the API lands): opt-in adapter telemetry
//! (`InstrumentTelemetry`, libgibson #143) exposing `bake_calls`, `bytes_hashed` and `uploads` as
//! DISTINCT counters, so a repeated identical frame proves `uploads == 0` AND `bake_calls == 0`
//! (lookup-before-bake), not merely the former.
//!
//! `TerminalGraphicsAdapter::telemetry()` / `FrameTelemetry` do not exist at `d249f17`.

compile_error!(
    "rc17_pending/bake_cost_on_hit.rs is a W1 target: it references the not-yet-landed adapter \
     telemetry counters (bake_calls / bytes_hashed / uploads). Promote to tests/ (and delete this \
     guard) once libgibson #143 telemetry lands."
);

/*  Sketch of the intended RED→GREEN witness, in terms of the W1 API:

#[test]
fn an_identical_frame_is_a_cache_hit_that_does_not_re_bake() {
    // Frame 1: a show-through keyed body bakes once and uploads once.
    // Commit. Frame 2: the SAME body, same metric.
    //   * uploads == 0 (already true at d249f17 — a residency hit),
    //   * bake_calls == 0  <-- the RED: at d249f17 the body re-bakes before the lookup.
    todo!("needs TerminalGraphicsAdapter::telemetry() with distinct bake/upload counters");
}
*/
