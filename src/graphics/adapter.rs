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
use crate::node::{FitIntent, ImageKey, Node, StageBake};
use crate::raster::{composite_over, RgbRaster, RgbaRaster};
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
    if let Some((raster, cols, rows, fallback, key, fit, show_through, stage_bake)) =
        node.pixel_source.as_ref().map(|ps| {
            (
                Arc::clone(&ps.raster),
                ps.cols,
                ps.rows,
                ps.fallback.clone(),
                ps.key,
                ps.fit,
                ps.show_through,
                ps.stage_bake.clone(),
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
                        // Route C (seam #146 default passthrough): when the driver resolved a
                        // stage bake for this show-through body AND this frame has usable physical
                        // metrics, composite the straight-alpha master over the real stage underlay
                        // PER PIXEL and upload an OPAQUE image, so the background comes through its
                        // transparent pixels perfectly and continuously with the half-block pane
                        // (Leah's contract: transparent = air). Without a resolved bake (a hand-built
                        // node, a keyless/non-stage body) or without metrics, the body keeps the
                        // per-cell show-through fallback below.
                        let baked = match (&stage_bake, metrics) {
                            (Some(bake), Some(m)) if show_through && !m.is_degenerate() => Some(
                                Arc::new(bake_passthrough(&raster, bake, m, cols, rows, fit)),
                            ),
                            _ => None,
                        };
                        let upload = baked.as_ref().unwrap_or(&raster);
                        match plan.place(cache, upload, place_cols, place_rows) {
                            BoxPlacement::Pixels { id, cells } => {
                                // An opaque passthrough bake uploads normal (opaque) placeholder
                                // cells — the background is already in the image. An un-baked
                                // show-through body instead emits the fitted block as keep-dest-bg
                                // placeholder cells and places ONLY that block (no reserved-box
                                // fill, no letterbox), so the aspect-fit margins stay the stage's
                                // own shimmer and the body composites its straight alpha over
                                // whatever the stage painted under each cell. A plain pixel body
                                // (no show-through) is byte-identical to the pre-seam path.
                                let surface = if show_through && baked.is_none() {
                                    placeholder_cells(id, place_cols, place_rows, true)
                                } else {
                                    cells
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

/// Bakes a straight-alpha master into an **opaque** raster that shows the stage underlay through
/// its transparent pixels *per pixel* (seam #146 route C — the default passthrough contract).
///
/// The master keeps its own full resolution. The underlay is sampled at the stage's own
/// half-block resolution — one sample per cell across, two per cell down, exactly the adjacent
/// pane's blockiness — over the fitted block's footprint `(origin, place_cols × 2·place_rows)` in
/// underlay pixels, nearest-upscaled onto the master grid; then the master is composited over it.
/// The terminal scales the result back onto the same `place_cols × place_rows` cell grid the fit
/// chose, so every originally-transparent pixel carries the exact stage pixel the pane shows:
/// continuous across the pane→box seam, and no coarser banding inside the box than outside. A
/// fully opaque master pixel stays the master; a partial one is an exact straight-alpha blend.
///
/// `origin` is the body's resolved absolute top-left in cells (from the driver's own layout), so
/// the sampled phase matches where the terminal finally paints the placeholder cells.
fn bake_passthrough(
    master: &RgbaRaster,
    bake: &StageBake,
    metrics: PhysicalMetrics,
    cols: u16,
    rows: u16,
    fit: FitIntent,
) -> RgbaRaster {
    let (w, h) = (master.width(), master.height());
    if w == 0 || h == 0 {
        return master.clone();
    }
    let (place_cols, place_rows, _) = fit_box(metrics, cols, rows, master, fit);
    let underlay = bake.underlay.as_ref();
    // Fitted-block footprint in underlay (half-block) pixels: 1 px per cell across, 2 per cell
    // down, anchored at the body's resolved absolute top-left. `fit_box` clamps both axes to ≥ 1,
    // so `fw ≥ 1` and `fh ≥ 2`.
    let (ux0, uy0) = (
        u32::from(bake.origin_cells.0),
        2 * u32::from(bake.origin_cells.1),
    );
    let fw = u32::from(place_cols);
    let fh = 2 * u32::from(place_rows);
    let (wu, hu) = (u32::from(w), u32::from(h));
    // Nearest-upscale the footprint into an RGB background at the master's resolution.
    let mut bg = RgbRaster::new(w, h);
    for my in 0..hu {
        let fy = (my * fh / hu).min(fh - 1);
        for mx in 0..wu {
            let fx = (mx * fw / wu).min(fw - 1);
            let rgb = underlay
                .get((ux0 + fx) as i32, (uy0 + fy) as i32)
                .unwrap_or((0, 0, 0));
            bg.set(mx as i32, my as i32, rgb);
        }
    }
    // Straight-alpha src-over, exact in integers; the result carries alpha 255 everywhere.
    composite_over(&mut bg, master, 0, 0);
    RgbaRaster::from_rgb(&bg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bake_passthrough_shows_underlay_through_transparent_pixels_and_is_opaque() {
        // cell_px (10, 20); a 2×2 offered box and a 1:2 master fit the whole box (place 2×2),
        // so the fitted footprint is 2 underlay px wide and 4 tall, anchored at (1, 2).
        let metrics = PhysicalMetrics::from_window_size((40, 80), (4, 4));
        assert_eq!(metrics.cell_px, (10, 20));
        // Underlay 8×8, every pixel distinct so a sample is identifiable.
        let mut underlay = RgbRaster::new(8, 8);
        for y in 0..8i32 {
            for x in 0..8i32 {
                underlay.set(x, y, (x as u8, y as u8, 7));
            }
        }
        // Master 10×20: left half fully transparent, right half opaque red.
        let mut master = RgbaRaster::new(10, 20);
        for y in 0..20 {
            for x in 0..10 {
                let px = if x < 5 {
                    [1, 2, 3, 0]
                } else {
                    [220, 0, 0, 255]
                };
                master.set(x, y, px);
            }
        }
        let bake = StageBake {
            underlay: Arc::new(underlay),
            origin_cells: (1, 1),
        };
        let out = bake_passthrough(&master, &bake, metrics, 2, 2, FitIntent::Contain);
        assert_eq!(
            (out.width(), out.height()),
            (10, 20),
            "master resolution kept"
        );
        // A transparent pixel carries the EXACT stage pixel the pane shows (ux0=1, uy0=2,
        // fw=2, fh=4): px (0,0) → underlay (1,2); px (0,19) → fy=3 → underlay (1,5);
        // px (4,10) → fx=0, fy=2 → underlay (1,4). Each comes out opaque.
        assert_eq!(out.get(0, 0), Some([1, 2, 7, 255]));
        assert_eq!(out.get(0, 19), Some([1, 5, 7, 255]));
        assert_eq!(out.get(4, 10), Some([1, 4, 7, 255]));
        // An opaque master pixel stays the master; the underlay is not consulted.
        assert_eq!(out.get(9, 0), Some([220, 0, 0, 255]));
        // Air reads as air AND the upload is fully opaque — no terminal alpha, no black box.
        assert!(
            out.pixels().iter().all(|p| p[3] == 255),
            "the passthrough bake is opaque everywhere",
        );
    }

    #[test]
    fn bake_passthrough_is_a_noop_on_an_empty_master() {
        let metrics = PhysicalMetrics::from_window_size((40, 80), (4, 4));
        let bake = StageBake {
            underlay: Arc::new(RgbRaster::new(8, 8)),
            origin_cells: (0, 0),
        };
        let empty = RgbaRaster::new(0, 0);
        let out = bake_passthrough(&empty, &bake, metrics, 2, 2, FitIntent::Contain);
        assert_eq!((out.width(), out.height()), (0, 0));
    }
}
