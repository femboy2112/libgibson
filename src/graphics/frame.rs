//! The terminal adapter's per-frame graphics plan for the kitty placeholder route (v0.9 design,
//! `docs/design/v0.9-kitty-graphics-route.md` section 18).
//!
//! GREEN: the behaviour is pinned by `tests/kitty_frame_plan.rs`.
//!
//! Bytes and `Surface`s only: nothing here writes to a terminal, and nothing is wired into the
//! renderer, `Context` or the session.

use super::kitty::{
    kitty_delete, kitty_place_virtual, placeholder_cells, ImageCache, ResidentImage,
    MAX_PLACEHOLDER_DIM,
};
use crate::raster::RgbaRaster;
use crate::surface::Surface;
use std::collections::{BTreeMap, BTreeSet};
use std::mem;

/// Why a box was not drawn with placeholders. The caller draws the cell-encoder form instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BoxFallback {
    /// The image is refused: `ImageCache::ensure` refused it (empty, or over `max_upload_bytes`),
    /// or showing it would need a second eviction while one eviction delete is still unconfirmed
    /// (design section 18, rule 10: residency never exceeds the cap plus one).
    Refused,
    /// The same image id already has a box of a different size in this frame (design section 7:
    /// one box size per id).
    SizeConflict,
    /// The box has zero columns or zero rows.
    EmptyBox,
    /// A keyed body asked for physical (measured-rectangle) placement, but no usable physical
    /// metric was available this frame — the terminal reported no pixel size, or none was
    /// measured yet (a degenerate [`PhysicalMetrics`](super::metrics::PhysicalMetrics)). The box
    /// keeps its truthful cell fallback rather than place against an invented rectangle (kitty
    /// living-stage seam, `femboy2112/libgibson#146`; issue #146's "truthful fallback"). A
    /// keyless pixel box never takes this path — it is cell-space by definition and ignores
    /// metrics.
    NoMetrics,
    /// This frame's upload-byte budget ([`CacheLimits::max_frame_bytes`](super::kitty::CacheLimits::max_frame_bytes))
    /// is already spent by earlier uploads, so this fresh upload is deferred to a later frame;
    /// the box keeps the cell encoder this frame. The cache is left untouched, so the next frame
    /// re-attempts the upload (design section 18: the rest is deferred to later frames). The
    /// first upload of a frame is always admitted, so an image larger than the whole budget is
    /// never starved.
    FrameBudget,
}

/// What `KittyFramePlan::place` decided for one image box.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BoxPlacement {
    /// Paint `cells` into the box. Its graphics bytes are queued in the plan.
    Pixels {
        /// The image id the cells carry.
        id: u32,
        /// The `cols x rows` placeholder cells (see `placeholder_cells`).
        cells: Surface,
    },
    /// Paint the cell-encoder form of the same box; nothing was queued for it.
    Fallback(BoxFallback),
}

/// Where the in-flight frame is in its life.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// No frame to confirm: fresh, committed or reset.
    #[default]
    Idle,
    /// `begin_frame` ran; `end_frame` has not handed the bytes over yet.
    Open,
    /// `end_frame` handed the bytes over; `commit` has not confirmed the write yet.
    Ended,
}

/// The start of an upload APC (`ESC _ G a=t`). `ImageCache::ensure` returns "eviction deletes,
/// then the transmit", and a base64 payload never contains ESC, so the first occurrence splits
/// the two exactly.
const UPLOAD_APC: &[u8] = b"\x1b_Ga=t";

/// **EXPERIMENTAL** per-frame graphics plan, owned by the terminal adapter (design section 16,
/// ruling 5). Not part of `Renderer` or `Context`.
///
/// Per frame: [`begin_frame`](Self::begin_frame), one [`place`](Self::place) per image box,
/// [`end_frame`](Self::end_frame) (the bytes to write before the frame's cell bytes, in the same
/// transaction), then [`commit`](Self::commit) once the write succeeded.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct KittyFramePlan {
    fallbacks: Vec<BoxFallback>,
    phase: Phase,
    /// Committed placement records: image id to the box size it was last placed at.
    placed: BTreeMap<u32, (u16, u16)>,
    /// Ids uploaded by an abandoned frame: the cache thinks they are resident, the terminal may
    /// not have them.
    suspect: BTreeSet<u32>,
    /// Eviction-delete bytes carried by the current frame and not yet confirmed written.
    unconfirmed_evictions: Vec<u8>,
    /// The in-flight frame: uploads (with their eviction deletes), resize deletes, placements.
    uploads: Vec<u8>,
    deletes: Vec<u8>,
    places: Vec<u8>,
    /// Ids the in-flight frame uploaded (suspect if the frame is abandoned).
    frame_uploaded: Vec<u32>,
    /// The first box size each id got in the in-flight frame (recorded on commit).
    frame_sizes: BTreeMap<u32, (u16, u16)>,
    /// Base64 payload bytes allowed per frame ([`CacheLimits::max_frame_bytes`](super::kitty::CacheLimits::max_frame_bytes)).
    /// `0` disables the budget: the standalone plan is unbudgeted, so a caller that drives it
    /// directly sees no deferral. The adapter sets this from its cache limits.
    frame_budget_bytes: usize,
    /// Base64 payload bytes that fresh uploads have queued in the in-flight frame, measured
    /// against `frame_budget_bytes`. Reset by [`begin_frame`](Self::begin_frame).
    frame_payload_bytes: usize,
}

impl KittyFramePlan {
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn queued_uploads(&self) -> usize {
        self.frame_uploaded.len()
    }

    /// A plan whose per-frame upload budget is `max_frame_bytes` base64 payload bytes (the
    /// [`CacheLimits::max_frame_bytes`](super::kitty::CacheLimits::max_frame_bytes) value). `0`
    /// means unbudgeted. The terminal adapter builds the plan this way so the live route enforces
    /// the budget; [`new`](Self::new) stays unbudgeted for direct callers and tests.
    pub fn with_budget(max_frame_bytes: usize) -> Self {
        Self {
            frame_budget_bytes: max_frame_bytes,
            ..Self::default()
        }
    }

    /// Starts a frame. Anything the previous frame emitted but never committed is treated as not
    /// resident.
    pub fn begin_frame(&mut self) {
        if self.phase != Phase::Idle {
            // Ended-not-committed or never ended: the write is not confirmed, so the ids it
            // uploaded are suspect and its queued bytes are dropped. Unconfirmed evictions stay.
            self.suspect.extend(mem::take(&mut self.frame_uploaded));
        }
        self.uploads.clear();
        self.deletes.clear();
        self.places.clear();
        self.frame_uploaded.clear();
        self.frame_sizes.clear();
        self.fallbacks.clear();
        self.frame_payload_bytes = 0;
        // An eviction delete the cache already paid for is re-sent, first, ahead of any upload.
        self.uploads.extend_from_slice(&self.unconfirmed_evictions);
        self.phase = Phase::Open;
    }

    /// Plans one image box of `cols x rows` cells for `raster`. The caller has already passed
    /// `pixel_route`; this decides residency, queues the graphics bytes and returns the cells.
    /// A box that would need an eviction while an earlier eviction delete is unconfirmed (in this
    /// frame or an abandoned one) returns `Fallback(Refused)`, is reported and queues nothing.
    /// Calling it with no open frame starts one.
    pub fn place(
        &mut self,
        cache: &mut ImageCache,
        raster: &RgbaRaster,
        cols: u16,
        rows: u16,
    ) -> BoxPlacement {
        if self.phase != Phase::Open {
            self.begin_frame();
        }
        if cols == 0 || rows == 0 {
            return self.fall_back(BoxFallback::EmptyBox);
        }
        // Per-frame upload budget (CacheLimits::max_frame_bytes). Peek the fresh-upload payload
        // before `ensure` (same discipline as rule 10): a box that would push this frame past the
        // budget is deferred, leaving the cache untouched so the next frame re-attempts it. The
        // first upload of a frame is always admitted (`frame_payload_bytes == 0`), so an image
        // larger than the whole budget still makes progress instead of never appearing. A hit or
        // a refused image reports 0 payload and is never deferred for budget.
        let upload_estimate = if self.frame_budget_bytes != 0 {
            cache.would_upload_payload_bytes(raster)
        } else {
            0
        };
        if upload_estimate != 0
            && self.frame_payload_bytes != 0
            && self.frame_payload_bytes.saturating_add(upload_estimate) > self.frame_budget_bytes
        {
            return self.fall_back(BoxFallback::FrameBudget);
        }

        // Rule 10: peek before `ensure`, so a refused box leaves the cache untouched.
        if cache.would_evict(raster) && !self.unconfirmed_evictions.is_empty() {
            return self.fall_back(BoxFallback::Refused);
        }
        let (mut id, mut upload) = cache.ensure(raster);
        if id == 0 {
            return self.fall_back(BoxFallback::Refused);
        }
        if upload.is_none() && self.suspect.contains(&id) {
            // Resident in the cache, but its upload was never confirmed written: upload again.
            cache.forget(id);
            (id, upload) = cache.ensure(raster);
            if id == 0 {
                return self.fall_back(BoxFallback::Refused);
            }
        }
        let fresh = upload.is_some();
        if let Some(bytes) = upload {
            let split = bytes
                .windows(UPLOAD_APC.len())
                .position(|w| w == UPLOAD_APC)
                .unwrap_or(bytes.len());
            self.unconfirmed_evictions
                .extend_from_slice(&bytes[..split]);
            self.uploads.extend_from_slice(&bytes);
            self.frame_uploaded.push(id);
            self.suspect.remove(&id);
            // Charge this fresh upload's base64 payload against the frame budget. `upload_estimate`
            // is the payload the budget peek measured; it is 0 both when the budget is disabled
            // and on the suspect re-upload path (the content read as resident at peek time), so
            // that path under-counts rather than over-defers — safe for the bound.
            self.frame_payload_bytes = self.frame_payload_bytes.saturating_add(upload_estimate);
        }

        self.place_image(id, cols, rows, fresh)
    }

    /// Plans an exact residency hit without requiring its raster. An unconfirmed upload must
    /// go through the ordinary path, which can rebuild and retransmit it.
    pub(super) fn place_resident(
        &mut self,
        cache: &mut ImageCache,
        image: ResidentImage,
        cols: u16,
        rows: u16,
    ) -> Option<BoxPlacement> {
        if self.phase != Phase::Open {
            self.begin_frame();
        }
        if self.suspect.contains(&image.id) || !cache.touch_resident(image) {
            return None;
        }
        Some(self.place_image(image.id, cols, rows, false))
    }

    fn place_image(&mut self, id: u32, cols: u16, rows: u16, fresh: bool) -> BoxPlacement {
        let size = (cols.min(MAX_PLACEHOLDER_DIM), rows.min(MAX_PLACEHOLDER_DIM));
        if self.frame_sizes.get(&id).is_some_and(|&s| s != size) {
            return self.fall_back(BoxFallback::SizeConflict);
        }
        if fresh {
            // An upload implies a fresh placement; a recorded size may be stale (rule 5).
            self.places.extend(kitty_place_virtual(id, size.0, size.1));
        } else if !self.frame_sizes.contains_key(&id) {
            match self.placed.get(&id).copied() {
                Some(recorded) if recorded == size => {}
                Some(_) => {
                    self.deletes.extend(kitty_delete(id, false));
                    self.places.extend(kitty_place_virtual(id, size.0, size.1));
                }
                None => self.places.extend(kitty_place_virtual(id, size.0, size.1)),
            }
        }
        self.frame_sizes.insert(id, size);
        BoxPlacement::Pixels {
            id,
            // The plan builds the structural (background-free) placeholder cells; an optional box
            // background is a cosmetic concern of the terminal adapter, which alone knows the
            // reserved cell box and the body's fitted sub-box (the letterbox), so it applies the
            // background and the margin fill there (seam #146). Keeping it out of the plan leaves
            // this residency/upload engine — and its `tests/kitty_frame_plan.rs` pins — untouched.
            cells: placeholder_cells(id, size.0, size.1, false),
        }
    }

    pub(super) fn fall_back(&mut self, why: BoxFallback) -> BoxPlacement {
        self.fallbacks.push(why);
        BoxPlacement::Fallback(why)
    }

    /// Ends the frame and returns all of its graphics bytes: uploads (with any eviction deletes
    /// `ImageCache::ensure` put in front of them), then deletes, then placements. Empty when
    /// nothing changed. Write them before the frame's cell bytes, then call
    /// [`commit`](Self::commit).
    pub fn end_frame(&mut self) -> Vec<u8> {
        if self.phase != Phase::Open {
            return Vec::new();
        }
        self.phase = Phase::Ended;
        let mut out = mem::take(&mut self.uploads);
        out.append(&mut self.deletes);
        out.append(&mut self.places);
        out
    }

    /// Confirms that the bytes of the last [`end_frame`](Self::end_frame) were written
    /// successfully: only then are its uploads resident and its placements recorded.
    pub fn commit(&mut self) {
        if self.phase != Phase::Ended {
            return;
        }
        self.placed.append(&mut self.frame_sizes);
        self.frame_uploaded.clear();
        self.unconfirmed_evictions.clear();
        self.phase = Phase::Idle;
    }

    /// Forgets all residency and placement records and any unconfirmed eviction delete. For
    /// teardown and torn-write recovery, after the caller has written the delete-all bytes and
    /// cleared its `ImageCache`. The per-frame upload budget is configuration, not residency, so
    /// it survives the reset.
    pub fn reset(&mut self) {
        let budget = self.frame_budget_bytes;
        *self = Self::default();
        self.frame_budget_bytes = budget;
    }

    /// The fallbacks `place` reported since the last [`begin_frame`](Self::begin_frame), in order.
    pub fn fallbacks(&self) -> &[BoxFallback] {
        &self.fallbacks
    }
}
