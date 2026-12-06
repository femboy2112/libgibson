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
use super::kitty::{
    pixel_route, placeholder_cells, CacheLimits, FallbackReason, ImageCache, PixelRoute,
    MAX_PLACEHOLDER_DIM,
};
use super::metrics::PhysicalMetrics;
use crate::capability::{Capability, ColorDepth};
use crate::cell::{Cell, Color, Style};
use crate::node::{FitIntent, ImageKey, Node};
use crate::raster::RgbaRaster;
use crate::surface::Surface;
use std::collections::BTreeMap;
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

/// Readback for one keyed body placed as pixels this frame (kitty living-stage seam,
/// `femboy2112/libgibson#146` READBACK). It makes the physical-placement route inspectable: an
/// application can confirm the body resolved to a resident id, see the placeholder cell box the
/// adapter chose for the measured rectangle, and compare the master it uploaded against the
/// rectangle the terminal samples it down to.
///
/// Only keyed bodies (placed via [`pixel_image_keyed`](crate::ui::element::pixel_image_keyed))
/// produce a record; a keyless, cell-space pixel box does not. All sizes are what the adapter
/// planned for the frame — `uploaded_px` is the master as uploaded once and reused across
/// resizes; `sampled_px` is `cell_box` times the measured pixels-per-cell.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PlacedImage {
    /// The consumer's key for this body.
    pub key: ImageKey,
    /// The resident image id the body resolved to this frame.
    pub id: u32,
    /// The placeholder cell box chosen for the measured rectangle, `(cols, rows)` — aspect-fit
    /// so `cols * cell_px.0 : rows * cell_px.1` matches the master's aspect ratio.
    pub cell_box: (u16, u16),
    /// The cell box the layout offered the body before the aspect fit, `(cols, rows)`.
    pub available_cells: (u16, u16),
    /// The master raster's own pixel size, `(width, height)` — uploaded once and reused.
    pub uploaded_px: (u32, u32),
    /// The pixel rectangle the terminal samples the master down to, `(width, height)` =
    /// `cell_box` times the measured pixels-per-cell.
    pub sampled_px: (u32, u32),
    /// The author's declared fit intent. Under the default terminal-side fit, `Cover` and
    /// `PortraitCrop` realize as an aspect-preserving contain (whole body, no distortion); a true
    /// crop needs the dormant libgibson-side resample path, not armed here. The declared intent
    /// is recorded verbatim so a consumer can tell what was asked from what was realized.
    pub fit: FitIntent,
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
    /// The physical window metrics the session pushes each frame (`None` until the first frame,
    /// on a headless/non-interactive session, or on a terminal that reports no pixel size). A
    /// keyed body is fitted into the measured rectangle only when these are present and
    /// non-degenerate; otherwise it keeps its cell fallback. Keyless pixel boxes ignore this.
    metrics: Option<PhysicalMetrics>,
    /// This frame's keyed-body placements, by key — the inspectable READBACK, cleared and
    /// rebuilt on every [`adapt`](Self::adapt).
    placements: BTreeMap<ImageKey, PlacedImage>,
    /// The key of the most recently placed keyed body in the last [`adapt`](Self::adapt), for
    /// [`last_placement`](Self::last_placement).
    last_placement: Option<ImageKey>,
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
    /// frame (see [`BoxFallback::FrameBudget`]). The
    /// limits are retained so [`reset`](Self::reset) rebuilds the cache with them, not defaults.
    pub fn with_cache_limits(limits: CacheLimits) -> Self {
        Self {
            limits,
            cache: ImageCache::with_limits(limits),
            plan: KittyFramePlan::with_budget(limits.max_frame_bytes),
            metrics: None,
            placements: BTreeMap::new(),
            last_placement: None,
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
        // The keyed-body readback reflects the latest frame only.
        self.placements.clear();
        self.last_placement = None;
        // Nothing to do unless the tree actually carries a pixel-image box.
        if !has_pixel_source(root) {
            return report;
        }
        let route = pixel_route(cap, depth, force, get_env);
        if matches!(route, PixelRoute::Pixels) {
            self.plan.begin_frame();
        }
        // `limits` is only consulted on `reset`; split-borrow the fields the walk needs here.
        // Named exhaustively (not `..`) so a new field forces this site to be revisited.
        let Self {
            cache,
            plan,
            metrics,
            placements,
            last_placement,
            limits: _,
        } = self;
        adapt_tree(
            root,
            route,
            *metrics,
            cache,
            plan,
            placements,
            last_placement,
            &mut report,
        );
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

    /// Sets the physical window metrics for the next [`adapt`](Self::adapt). The session pushes
    /// these each frame from `crossterm::terminal::window_size`. `None` (or a degenerate metric)
    /// means no keyed body can be physically placed this frame — it keeps its cell fallback.
    /// Keyless pixel boxes ignore this entirely, so a keyless build is unchanged whether or not
    /// metrics are ever set.
    pub fn set_physical_metrics(&mut self, metrics: Option<PhysicalMetrics>) {
        self.metrics = metrics;
    }

    /// The physical window metrics last set, for inspection.
    pub fn physical_metrics(&self) -> Option<PhysicalMetrics> {
        self.metrics
    }

    /// Readback for the most recently placed keyed body in the last [`adapt`](Self::adapt), or
    /// `None` if no keyed body was placed as pixels that frame. See [`PlacedImage`].
    pub fn last_placement(&self) -> Option<PlacedImage> {
        self.last_placement
            .and_then(|k| self.placements.get(&k).copied())
    }

    /// Readback for a specific keyed body in the last [`adapt`](Self::adapt), by key.
    pub fn placement(&self, key: ImageKey) -> Option<PlacedImage> {
        self.placements.get(&key).copied()
    }
}

/// Whether `node` or any descendant carries a pixel-image source.
fn has_pixel_source(node: &Node) -> bool {
    node.pixel_source.is_some() || node.children.iter().any(has_pixel_source)
}

/// The placeholder box the route chose for one pixel box: `(cols, rows, sampled_px)`. `sampled_px`
/// is `Some` (the measured pixel rectangle, for the readback) for a keyed body and `None` for a
/// keyless box (which carries no physical readback). Wrapped in `Option` by the caller: `None`
/// there means a keyed body had no usable metric and keeps its cell fallback.
type PlanBox = (u16, u16, Option<(u32, u32)>);

/// One walk that sets every pixel-image box's children for this frame, deterministically,
/// from the (never-removed) `pixel_source`: placeholder cells on the pixel route, the kept
/// fitted cells on any fallback. Non-destructive and idempotent, so a persistent tree
/// rendered repeatedly re-derives the route each frame (design section 9 rule 2).
#[allow(clippy::too_many_arguments)]
fn adapt_tree(
    node: &mut Node,
    route: PixelRoute,
    metrics: Option<PhysicalMetrics>,
    cache: &mut ImageCache,
    plan: &mut KittyFramePlan,
    placements: &mut BTreeMap<ImageKey, PlacedImage>,
    last_placement: &mut Option<ImageKey>,
    report: &mut RouteReport,
) {
    // Extract everything needed from the (never-removed) `pixel_source` as owned values up front;
    // the immutable borrow ends with the `map` (NLL), leaving `node.children` free to rewrite
    // below. `fallback` is moved into at most one of the mutually-exclusive arms.
    if let Some((raster, cols, rows, fallback, key, fit, background)) =
        node.pixel_source.as_ref().map(|ps| {
            (
                Arc::clone(&ps.raster),
                ps.cols,
                ps.rows,
                ps.fallback.clone(),
                ps.key,
                ps.fit,
                ps.background,
            )
        })
    {
        match route {
            PixelRoute::Fallback(reason) => {
                node.children = fallback;
                report.boxes.push(BoxRoute::RouteFallback(reason));
            }
            PixelRoute::Pixels => {
                // Decide the placeholder box for this pixel box before touching the plan:
                //  - a KEYED body with usable metrics is aspect-fit into the measured rectangle,
                //    and carries a readback (`Some` sampled pixels);
                //  - a KEYLESS body uses the lowered cell box exactly as before (metrics ignored,
                //    no readback) — byte-for-byte the pre-seam behaviour;
                //  - a KEYED body with no usable metric has no rectangle to fit, so it keeps its
                //    truthful cell fallback (`NoMetrics`) rather than place against an invented one.
                let plan_box: Option<PlanBox> = match key {
                    Some(_) => match metrics {
                        Some(m) if !m.is_degenerate() => {
                            let (pc, pr, sampled) = fit_box(m, cols, rows, &raster, fit);
                            Some((pc, pr, Some(sampled)))
                        }
                        _ => None,
                    },
                    None => Some((cols, rows, None)),
                };
                match plan_box {
                    // A keyed body with no usable metric: keep the truthful cell fallback.
                    None => {
                        node.children = fallback;
                        report
                            .boxes
                            .push(BoxRoute::PlanFallback(BoxFallback::NoMetrics));
                    }
                    Some((place_cols, place_rows, sampled)) => {
                        match plan.place(cache, &raster, place_cols, place_rows) {
                            BoxPlacement::Pixels { id, cells } => {
                                // `None` background: use the plan's placeholder cells exactly, so
                                // this box is byte-identical to the pre-seam pixel path. `Some(c)`:
                                // fill the whole reserved `cols x rows` box with `c` and lay the
                                // fitted (now `bg = c`) placeholder cells at the top-left inside
                                // it, so the aspect-fit margins carry `c` too rather than the
                                // terminal default, without moving the body (seam #146 geometry
                                // ruling). The keyless path has `place == (cols, rows)`, so the
                                // fill is fully overlapped — same bytes as the placeholder cells.
                                let surface = match background {
                                    None => cells,
                                    Some(c) => letterbox(id, place_cols, place_rows, cols, rows, c),
                                };
                                node.children = vec![Node::raster(surface)];
                                // Readback only for a keyed body (`sampled` is `Some`); a keyless
                                // box carries none.
                                if let (Some(key), Some(sampled_px)) = (key, sampled) {
                                    placements.insert(
                                        key,
                                        PlacedImage {
                                            key,
                                            id,
                                            cell_box: (place_cols, place_rows),
                                            available_cells: (cols, rows),
                                            uploaded_px: (
                                                raster.width() as u32,
                                                raster.height() as u32,
                                            ),
                                            sampled_px,
                                            fit,
                                        },
                                    );
                                    *last_placement = Some(key);
                                }
                                report.boxes.push(BoxRoute::Pixels { id });
                            }
                            BoxPlacement::Fallback(why) => {
                                node.children = fallback;
                                report.boxes.push(BoxRoute::PlanFallback(why));
                            }
                        }
                    }
                }
            }
        }
    }
    for child in &mut node.children {
        adapt_tree(
            child,
            route,
            metrics,
            cache,
            plan,
            placements,
            last_placement,
            report,
        );
    }
}

/// Chooses the placeholder cell box for a keyed body fitted into the measured rectangle, and the
/// pixel rectangle the terminal will sample the master down to.
///
/// The box the layout offered is `avail_cols x avail_rows` cells; the measured metric gives
/// pixels-per-cell, so the offered rectangle in pixels is `(avail_cols*cell_w, avail_rows*cell_h)`.
/// The returned cell box is the largest that fits inside the offered one while matching the
/// master's aspect ratio (`uniform contain`), so the terminal — which scales the resident image
/// to exactly fill the placeholder grid — renders the body without distortion.
///
/// `Cover` and `PortraitCrop` currently realize as this same aspect-preserving contain (whole
/// body, no distortion): a true crop would require re-uploading a cropped raster, the dormant
/// libgibson-side resample path (seam #146 fit fork, option (b)), which is not armed here. The
/// declared intent is still carried into the readback so a consumer can see what was asked.
///
/// `metrics` is assumed non-degenerate (the caller checks); every axis below is therefore
/// nonzero, and `u64` arithmetic keeps the pixel products from overflowing.
fn fit_box(
    metrics: PhysicalMetrics,
    avail_cols: u16,
    avail_rows: u16,
    raster: &RgbaRaster,
    _fit: FitIntent,
) -> (u16, u16, (u32, u32)) {
    let (cell_w, cell_h) = (metrics.cell_px.0 as u64, metrics.cell_px.1 as u64);
    let img_w = (raster.width() as u64).max(1);
    let img_h = (raster.height() as u64).max(1);
    let avail_w = avail_cols as u64 * cell_w;
    let avail_h = avail_rows as u64 * cell_h;

    // Uniform scale, largest that fits: compare aspect ratios by cross-multiplication (no floats).
    // width-bound when avail is relatively narrower than the image (avail_w/avail_h <= img_w/img_h).
    let (disp_w, disp_h) = if avail_w * img_h <= avail_h * img_w {
        (avail_w, avail_w * img_h / img_w)
    } else {
        (avail_h * img_w / img_h, avail_h)
    };

    // Back to a cell box: round to nearest cell, keep at least one, never exceed the offered box
    // or the placeholder-dimension ceiling the frame plan enforces (so `sampled_px` matches what
    // is actually placed).
    let cap_cols = avail_cols.min(MAX_PLACEHOLDER_DIM) as u64;
    let cap_rows = avail_rows.min(MAX_PLACEHOLDER_DIM) as u64;
    let place_cols = round_div(disp_w, cell_w).clamp(1, cap_cols.max(1)) as u16;
    let place_rows = round_div(disp_h, cell_h).clamp(1, cap_rows.max(1)) as u16;
    let sampled_px = (
        place_cols as u32 * metrics.cell_px.0 as u32,
        place_rows as u32 * metrics.cell_px.1 as u32,
    );
    (place_cols, place_rows, sampled_px)
}

/// Integer division rounded to nearest (ties up). `divisor` is nonzero at every call site.
fn round_div(numerator: u64, divisor: u64) -> u64 {
    (numerator + divisor / 2) / divisor
}

/// The pixel box for a keyed/keyless body **with a background** `c` (seam #146): a `box_cols x
/// box_rows` surface — the whole reserved cell box — filled with `c`, with the `fit_cols x
/// fit_rows` fitted placeholder cells (for image `id`, now carrying `bg = c`) composited at the
/// **top-left**. The fill gives the aspect-fit margins the background `c` instead of the terminal
/// default, and the fitted cells give the body itself `c` to composite its straight alpha over.
///
/// Top-left, not centred (GOD geometry ruling, seam #146): turning on a background must change
/// only the *colour* behind the body, never its *position*. The background-free path (which is
/// the exact render the approved composition was signed off on) lays the fitted block at the box
/// origin, so the fill is placed around it — right/bottom margins only — leaving the body
/// byte-position-identical. Centring would shift the body within an approved frame for no visual
/// gain: once `c` is the surrounding surface's own colour the margins are invisible anyway. For a
/// keyless box `fit == box`, so the fill is fully overlapped and this is just the placeholder
/// cells over a `c` ground. The placeholder cells carry their own row/column diacritics, so the
/// terminal maps each to its part of the image by the diacritics, never by screen position.
fn letterbox(
    id: u32,
    fit_cols: u16,
    fit_rows: u16,
    box_cols: u16,
    box_rows: u16,
    c: Color,
) -> Surface {
    let mut surface = Surface::new(box_cols, box_rows);
    let area = surface.area();
    surface.fill_rect(area, Cell::space(Style::new().bg(c)));
    let fitted = placeholder_cells(id, fit_cols, fit_rows, Some(c));
    // Top-left: the fitted block sits at the box origin, exactly where the background-free path
    // puts it, so the background never moves the body (only the surrounding margins gain `c`).
    surface.blit_transparent_at(&fitted, 0, 0);
    surface
}
