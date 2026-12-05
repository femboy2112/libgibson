//! The terminal graphics adapter: the per-frame, per-box kitty-vs-cell decision on
//! the lowered frame (v0.9 kitty graphics route, `docs/design/v0.9-kitty-graphics-route.md`
//! sections 9, 12, 15). Owns the standalone [`KittyFramePlan`] and its [`ImageCache`]
//! (section 16 ruling 5); it holds no reference to the renderer, `Context` or a writer.
//!
//! One call to [`adapt`](TerminalGraphicsAdapter::adapt) rewrites every pixel-image box in a
//! lowered node tree **before layout**: on the pixel route it queues the frame's graphics
//! bytes and swaps the box's fitted cells for kitty placeholder cells; on fallback it leaves
//! the fitted cells exactly as the cell path lowered them, so a non-pixel build is
//! byte-identical. The renderer then drains [`take_graphics`](TerminalGraphicsAdapter::take_graphics)
//! into its transaction ahead of the frame's cell bytes and, once the write succeeds, calls
//! [`commit`](TerminalGraphicsAdapter::commit).

use super::frame::{BoxFallback, BoxPlacement, KittyFramePlan};
use super::kitty::{pixel_route, CacheLimits, FallbackReason, ImageCache, PixelRoute};
use crate::capability::{Capability, ColorDepth};
use crate::node::Node;
use std::sync::Arc;

/// What the adapter decided for one image box this frame — the per-frame route report of
/// section 9 rule 3, so an application can log "pixels unavailable, using the cell encoder".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BoxRoute {
    /// Painted as kitty placeholder cells for this resident image id.
    Pixels { id: u32 },
    /// The route gate (`pixel_route`) chose the cell encoder, for this reason.
    RouteFallback(FallbackReason),
    /// The route was pixels but the frame plan refused this box (residency / size / empty),
    /// so it keeps the cell encoder.
    PlanFallback(BoxFallback),
}

/// The per-frame report: one entry per pixel-image box, in tree order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RouteReport {
    /// One route outcome per pixel-image box encountered this frame, in tree (pre-order) order.
    pub boxes: Vec<BoxRoute>,
}

impl RouteReport {
    /// Whether any box this frame was actually painted as pixels.
    pub fn any_pixels(&self) -> bool {
        self.boxes
            .iter()
            .any(|b| matches!(b, BoxRoute::Pixels { .. }))
    }
}

/// The terminal's graphics adapter: a standalone owner of the kitty frame plan and image
/// cache, driven once per frame by the renderer. Not part of `Renderer` or `Context`
/// (section 16 ruling 5); a session holds one.
#[derive(Debug)]
#[non_exhaustive]
pub struct TerminalGraphicsAdapter {
    limits: CacheLimits,
    cache: ImageCache,
    plan: KittyFramePlan,
}

impl Default for TerminalGraphicsAdapter {
    /// Same as [`new`](Self::new): default cache limits, budgeted frame plan — so no caller gets
    /// a silently unbudgeted adapter.
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalGraphicsAdapter {
    pub fn new() -> Self {
        Self::with_cache_limits(CacheLimits::default())
    }

    /// An adapter whose image cache uses `limits` (residency cap, per-upload cap, per-frame
    /// upload budget, salt). The frame plan is budgeted from `limits.max_frame_bytes`, so the
    /// live route defers a box that would push a frame's uploads past the budget to a later
    /// frame (see [`BoxFallback::FrameBudget`](super::frame::BoxFallback::FrameBudget)). The
    /// limits are retained so [`reset`](Self::reset) rebuilds the cache with them, not defaults.
    pub fn with_cache_limits(limits: CacheLimits) -> Self {
        Self {
            limits,
            cache: ImageCache::with_limits(limits),
            plan: KittyFramePlan::with_budget(limits.max_frame_bytes),
        }
    }

    /// Rewrites every pixel-image box in `root` for one frame and returns the route report.
    ///
    /// Call this **before layout**. `cap`/`depth`/`force`/`get_env` are this frame's live
    /// route inputs (section 10); the decision is recomputed every frame (section 9 rule 2).
    /// On the pixel route, resident boxes have their fitted children replaced by placeholder
    /// cells and their graphics bytes queued; a box the plan refuses, or the whole frame when
    /// the route gate falls back, keeps the fitted cells the cell path produced. After this,
    /// call [`take_graphics`](Self::take_graphics), write those bytes before the cell bytes,
    /// then [`commit`](Self::commit) once the write succeeds.
    pub fn adapt(
        &mut self,
        root: &mut Node,
        cap: Capability,
        depth: ColorDepth,
        force: bool,
        get_env: impl Fn(&str) -> Option<String>,
    ) -> RouteReport {
        let mut report = RouteReport::default();
        // Nothing to do unless the tree actually carries a pixel-image box.
        if !has_pixel_source(root) {
            return report;
        }
        let route = pixel_route(cap, depth, force, get_env);
        if matches!(route, PixelRoute::Pixels) {
            self.plan.begin_frame();
        }
        // `limits` is only consulted on `reset`; split-borrow just `cache` and `plan` here.
        // Named exhaustively (not `..`) so a new field forces this site to be revisited.
        let Self {
            cache,
            plan,
            limits: _,
        } = self;
        adapt_tree(root, route, cache, plan, &mut report);
        report
    }

    /// The frame's graphics bytes: uploads (with their eviction deletes), resize deletes, then
    /// placements — to write **before** the frame's cell bytes, in the same transaction.
    /// Empty when nothing changed. See [`KittyFramePlan::end_frame`].
    pub fn take_graphics(&mut self) -> Vec<u8> {
        self.plan.end_frame()
    }

    /// Confirms the frame's graphics bytes were written: only now are its uploads resident and
    /// its placements recorded. Call after a successful write.
    pub fn commit(&mut self) {
        self.plan.commit();
    }

    /// Forgets all residency after a torn/uncertain write or a screen switch (section 8): the
    /// next pixel frame re-uploads. The caller is responsible for writing the delete-all
    /// recovery bytes; see [`teardown_bytes`](Self::teardown_bytes).
    pub fn reset(&mut self) {
        self.plan.reset();
        self.cache = ImageCache::with_limits(self.limits);
    }

    /// Free-delete bytes for every image id this adapter ever transmitted, for teardown
    /// (section 8). Empty when nothing was ever uploaded.
    pub fn teardown_bytes(&self) -> Vec<u8> {
        self.cache.teardown_bytes()
    }

    /// Every image id resident in this adapter's cache (evicted-but-unfreed ids included), for
    /// the session's process-global resident-id registry the panic hook drains. See
    /// [`ImageCache::transmitted_ids`](super::kitty::ImageCache::transmitted_ids).
    pub fn resident_image_ids(&self) -> Vec<u32> {
        self.cache.transmitted_ids()
    }
}

/// Whether `node` or any descendant carries a pixel-image source.
fn has_pixel_source(node: &Node) -> bool {
    node.pixel_source.is_some() || node.children.iter().any(has_pixel_source)
}

/// One walk that sets every pixel-image box's children for this frame, deterministically,
/// from the (never-removed) `pixel_source`: placeholder cells on the pixel route, the kept
/// fitted cells on any fallback. Non-destructive and idempotent, so a persistent tree
/// rendered repeatedly re-derives the route each frame (design section 9 rule 2).
fn adapt_tree(
    node: &mut Node,
    route: PixelRoute,
    cache: &mut ImageCache,
    plan: &mut KittyFramePlan,
    report: &mut RouteReport,
) {
    // Extract everything needed from the (never-removed) `pixel_source` as owned values up front;
    // the immutable borrow ends with the `map` (NLL), leaving `node.children` free to rewrite
    // below. `fallback` is moved into at most one of the mutually-exclusive arms.
    if let Some((raster, cols, rows, fallback)) = node.pixel_source.as_ref().map(|ps| {
        (
            Arc::clone(&ps.raster),
            ps.cols,
            ps.rows,
            ps.fallback.clone(),
        )
    }) {
        match route {
            PixelRoute::Fallback(reason) => {
                node.children = fallback;
                report.boxes.push(BoxRoute::RouteFallback(reason));
            }
            PixelRoute::Pixels => match plan.place(cache, &raster, cols, rows) {
                BoxPlacement::Pixels { id, cells } => {
                    node.children = vec![Node::raster(cells)];
                    report.boxes.push(BoxRoute::Pixels { id });
                }
                BoxPlacement::Fallback(why) => {
                    node.children = fallback;
                    report.boxes.push(BoxRoute::PlanFallback(why));
                }
            },
        }
    }
    for child in &mut node.children {
        adapt_tree(child, route, cache, plan, report);
    }
}
