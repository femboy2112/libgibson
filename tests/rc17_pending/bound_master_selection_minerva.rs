//! RC17 — PENDING RED (not in the cargo test graph; this cause lives in ProjectGHOST/Minerva, NOT
//! libgibson).
//!
//! Cause: "bound master selection (after a Being switch)" / VISUAL.md evidence row — "master_body()
//! holds one path in a process-wide OnceLock … keyed_native() paints its one master even when
//! shot() selected another view, expression or a head crop." That is Minerva source
//! (`src/avatar/canon.rs`, `src/glove/flow.rs`), not libgibson, so the RED reproduction belongs to
//! Minerva's W0 packet, against the Minerva types.
//!
//! libgibson's contribution to this cause is the EXONERATION CONTROL, and it IS landed and in the
//! test graph:
//!   tests/rc17_visual_cost_ceiling.rs::changed_master_at_same_key_re_selects_content_addressed
//! It proves libgibson is content-addressed — a changed master re-selects a new id at the same
//! key — so a stuck master after a Being switch is the consumer binding its selection upstream of
//! the raster, never a libgibson defect. Separating libgibson's correctness from Minerva's defect
//! here is the κ/σ split (the Aletheia working agreement): don't count one bearing as two.
//!
//! This file is a signpost only — there is no libgibson RED to author for this cause. It names the
//! Minerva packet so W1 routing is unambiguous.

compile_error!(
    "rc17_pending/bound_master_selection_minerva.rs is a signpost: the RED for 'bound master \
     selection' is Minerva's packet (canon.rs master_body OnceLock / flow.rs keyed_native), not \
     libgibson. libgibson's part is the exoneration control already in tests/rc17_visual_cost_ceiling.rs."
);
