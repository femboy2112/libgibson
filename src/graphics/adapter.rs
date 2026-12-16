//! The terminal graphics adapter: the per-frame, per-box kitty-vs-cell decision on
//! the lowered frame (v0.9 kitty graphics route, `docs/design/v0.9-kitty-graphics-route.md`
//! sections 9, 12, 15). Owns the standalone [`KittyFramePlan`] and its [`ImageCache`]
//! (section 16 ruling 5); it holds no reference to the renderer, `Context` or a writer.
//!
//! One call to [`adapt`](TerminalGraphicsAdapter::adapt) rewrites every pixel-image box in a
//! lowered node tree **before layout**: on the pixel route it queues the frame's graphics
//! bytes and swaps the box's fitted cells for kitty placeholder cells; on fallback it leaves
//! the fitted cells. Stage-resolved show-through bodies instead composite their cell fallback
//! over the same backdrop as their pixel route. The renderer then drains
//! [`take_graphics`](TerminalGraphicsAdapter::take_graphics)
//! into its transaction ahead of the frame's cell bytes and, once the write succeeds, calls
//! [`commit`](TerminalGraphicsAdapter::commit).

use super::frame::{BoxFallback, BoxPlacement, KittyFramePlan};
use super::kitty::{
    content_hash, pixel_route, placeholder_cells, CacheLimits, FallbackReason, ImageCache,
    PixelRoute, ResidentImage, MAX_PLACEHOLDER_DIM,
};
use super::metrics::PhysicalMetrics;
use crate::capability::{Capability, ColorDepth};
use crate::node::{FitIntent, ImageKey, Node, StageBake};
use crate::raster::{composite_over, downscale_area, RgbRaster, RgbaRaster, MAX_RASTER_DIMENSION};
use crate::Rect;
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

/// How this frame obtained its upload payload. Neither outcome certifies physical display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadDisposition {
    /// An upload is queued in the current frame transaction.
    Queued,
    /// The plan already holds the payload, from an earlier frame or box.
    Reused,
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

/// Work planned during the last adaptation, with collection enabled on the adapter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FrameTelemetry {
    /// Full-box keyed backdrop bakes executed on the CPU.
    pub bake_calls: usize,
    /// Raster dimension and RGBA bytes fed to content hashing, including repeated probes.
    pub bytes_hashed: usize,
    /// Image uploads queued during adaptation. A successful terminal write is a separate event.
    pub uploads: usize,
    /// Base64 payload bytes queued in this frame, excluding APC framing.
    pub upload_payload_bytes: usize,
}

/// Readback for one keyed body placed as pixels this frame (kitty living-stage seam,
/// `femboy2112/libgibson#146` READBACK). It makes the physical-placement route inspectable: an
/// application can confirm the body resolved to a resident id, see the placeholder cell box the
/// adapter chose for the measured rectangle, and compare the master it uploaded against the
/// rectangle the terminal samples it down to.
///
/// Only keyed bodies (placed via [`pixel_image_keyed`](crate::ui::element::pixel_image_keyed))
/// produce a record; a keyless, cell-space pixel box does not. All sizes describe the frame
/// plan. A Stage bake can be rebuilt when its backdrop, source or destination changes.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PlacedImage {
    /// The consumer's key for this body.
    pub key: ImageKey,
    /// The resident image id the body resolved to this frame.
    pub id: u32,
    /// The placeholder cell box chosen for the measured rectangle, `(cols, rows)`.
    /// A Stage bake fills it and carries the aspect-fit content inside it.
    pub cell_box: (u16, u16),
    /// The cell box the layout offered the body before the aspect fit, `(cols, rows)`.
    pub available_cells: (u16, u16),
    /// Absolute visible box from Stage layout, when the adapter received one.
    pub visible_cells: Option<Rect>,
    /// Payload raster size, `(width, height)`, including Stage backdrop where applicable.
    pub uploaded_px: (u32, u32),
    /// Measured physical destination `(width, height)` =
    /// `cell_box` times the measured pixels-per-cell.
    pub sampled_px: (u32, u32),
    /// Dimensions of the original source before sampling or compositing.
    pub source_px: (u32, u32),
    /// Unsalted fingerprint of the original RGBA content and dimensions. The registry uses
    /// exact bytes in addition to hashes for residency; this is diagnostic, not provenance.
    pub source_id: u64,
    /// The author's declared fit intent.
    pub fit: FitIntent,
    /// The delivered fit. Cover and PortraitCrop currently realize as Contain.
    pub realized_fit: FitIntent,
    /// Fit allocation in the payload raster, before the terminal places its cell grid.
    /// The source's own transparent pixels are included.
    pub content_px: Rect,
    /// The payload was reduced to respect the per-upload byte or axis limit.
    pub budget_limited: bool,
    /// Transaction-level upload disposition for this placement.
    pub upload: UploadDisposition,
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
    routes: BTreeMap<ImageKey, BoxRoute>,
    /// The key of the most recently placed keyed body in the last [`adapt`](Self::adapt), for
    /// [`last_placement`](Self::last_placement).
    last_placement: Option<ImageKey>,
    telemetry: Option<FrameTelemetry>,
    native_samples: BTreeMap<u32, ResidentNativeSample>,
}

struct NativeSampleInput<'a> {
    master: &'a Arc<RgbaRaster>,
    stage: Option<&'a StageBake>,
    cells: (u16, u16),
    size: (u16, u16),
}

/// An immutable, exact sample input and the cache generation that holds its result. Keeping
/// source references allows byte equality even if the Stage rebuilt its underlay Arc.
#[derive(Debug)]
struct ResidentNativeSample {
    master: Arc<RgbaRaster>,
    stage: Option<StageBake>,
    sample_size: (u16, u16),
    footprint_cells: (u16, u16),
    image: ResidentImage,
    source_id: u64,
}

impl ResidentNativeSample {
    fn matches(&self, input: &NativeSampleInput<'_>) -> bool {
        self.sample_size == input.size
            && (Arc::ptr_eq(&self.master, input.master) || self.master == *input.master)
            && match (&self.stage, input.stage) {
                (None, None) => true,
                (Some(a), Some(b)) => self.footprint_cells == input.cells && a == b,
                _ => false,
            }
    }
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
            routes: BTreeMap::new(),
            last_placement: None,
            telemetry: None,
            native_samples: BTreeMap::new(),
        }
    }

    /// Enables or disables counters for subsequent calls to [Self::adapt].
    pub fn set_telemetry_enabled(&mut self, enabled: bool) {
        self.telemetry = enabled.then(FrameTelemetry::default);
        self.cache.set_hash_telemetry(enabled);
    }

    /// Counters for the last planned frame, or no value if collection is disabled.
    pub fn telemetry(&self) -> Option<FrameTelemetry> {
        self.telemetry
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
        self.routes.clear();
        self.last_placement = None;
        if let Some(telemetry) = &mut self.telemetry {
            *telemetry = FrameTelemetry::default();
        }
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
            routes,
            last_placement,
            telemetry,
            native_samples,
            limits,
        } = self;
        adapt_tree(
            root,
            route,
            *metrics,
            depth != ColorDepth::Mono,
            cache,
            plan,
            placements,
            routes,
            last_placement,
            &mut report,
            telemetry,
            native_samples,
            limits.max_upload_bytes,
        );
        native_samples.retain(|&id, sample| cache.resident(id) == Some(sample.image));
        if let Some(telemetry) = telemetry {
            telemetry.bytes_hashed += cache.take_hash_bytes();
            if matches!(route, PixelRoute::Pixels) {
                telemetry.uploads = plan.queued_uploads();
                telemetry.upload_payload_bytes = plan.upload_payload_bytes();
            }
        }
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
        self.cache.set_hash_telemetry(self.telemetry.is_some());
        self.native_samples.clear();
        self.placements.clear();
        self.routes.clear();
        self.last_placement = None;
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

    /// The most recent adaptation's decision for a keyed source, including cell fallbacks.
    pub fn image_route(&self, key: ImageKey) -> Option<BoxRoute> {
        self.routes.get(&key).copied()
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
    color_cells: bool,
    cache: &mut ImageCache,
    plan: &mut KittyFramePlan,
    placements: &mut BTreeMap<ImageKey, PlacedImage>,
    routes: &mut BTreeMap<ImageKey, BoxRoute>,
    last_placement: &mut Option<ImageKey>,
    report: &mut RouteReport,
    telemetry: &mut Option<FrameTelemetry>,
    native_samples: &mut BTreeMap<u32, ResidentNativeSample>,
    max_upload_bytes: usize,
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
        let fallback_cells = || match stage_bake
            .as_ref()
            .filter(|_| color_cells && show_through && cols != 0 && rows != 0)
        {
            Some(bake) => {
                let size = (u32::from(cols), 2 * u32::from(rows));
                let composed = compose_passthrough(&raster, bake, size, (cols, rows), false);
                vec![Node::raster(composed.to_surface())]
            }
            None => fallback,
        };
        let disposition = match route {
            PixelRoute::Fallback(reason) => {
                node.children = fallback_cells();
                BoxRoute::RouteFallback(reason)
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
                        node.children = fallback_cells();
                        BoxRoute::PlanFallback(BoxFallback::NoMetrics)
                    }
                    Some((place_cols, place_rows, sampled)) => {
                        // Route C (seam #146 default passthrough): when the driver resolved a
                        // stage bake for this show-through body AND this frame has usable physical
                        // metrics, bake an OPAQUE image spanning the body's WHOLE reserved box — the
                        // straight-alpha master contain-fit over the real stage underlay, sampled
                        // per pixel across the entire box — so the background comes through its
                        // transparent pixels AND the aspect-fit margins perfectly and continuously
                        // with the half-block pane (Leah's contract: transparent = air), with no
                        // black margin and no sub-cell letterbox. Without a resolved bake (a
                        // hand-built node, a keyless/non-stage body) or without metrics, the body
                        // keeps the per-cell show-through fallback below.
                        let source_px = (u32::from(raster.width()), u32::from(raster.height()));
                        let size = metrics.filter(|m| show_through && !m.is_degenerate());
                        let stage = stage_bake.as_ref().zip(size);
                        let (stage, place, desired_px) = match stage {
                            Some((stage, metrics)) => {
                                (Some(stage), (cols, rows), bake_size(metrics, cols, rows))
                            }
                            None => (None, (place_cols, place_rows), source_px),
                        };
                        let bounded = bounded_size(desired_px, max_upload_bytes);
                        let (placement, source_id) = if cols == 0 || rows == 0 {
                            (plan.fall_back(BoxFallback::EmptyBox), None)
                        } else if stage.is_some()
                            || key.is_some() && raw_bytes(source_px) > max_upload_bytes as u64
                        {
                            match bounded.filter(|_| {
                                place.0 <= MAX_PLACEHOLDER_DIM && place.1 <= MAX_PLACEHOLDER_DIM
                            }) {
                                Some(size) => {
                                    let (placed, source_id) = place_native_sample(
                                        NativeSampleInput {
                                            master: &raster,
                                            stage,
                                            cells: place,
                                            size,
                                        },
                                        plan,
                                        cache,
                                        native_samples,
                                        telemetry,
                                        max_upload_bytes,
                                    );
                                    (placed, source_id)
                                }
                                None => (plan.fall_back(BoxFallback::Refused), None),
                            }
                        } else {
                            (plan.place(cache, &raster, place.0, place.1), None)
                        };
                        match placement {
                            BoxPlacement::Pixels { id, cells } => {
                                // An opaque passthrough bake uploads normal (opaque) placeholder
                                // cells — the background is already in the image. An un-baked
                                // show-through body instead emits the fitted block as keep-dest-bg
                                // placeholder cells and places ONLY that block (no reserved-box
                                // fill, no letterbox), so the aspect-fit margins stay the stage's
                                // own shimmer and the body composites its straight alpha over
                                // whatever the stage painted under each cell. A plain pixel body
                                // (no show-through) is byte-identical to the pre-seam path.
                                let surface = if show_through && stage.is_none() {
                                    placeholder_cells(id, place_cols, place_rows, true)
                                } else {
                                    cells
                                };
                                node.children = vec![Node::raster(surface)];
                                if let (Some(key), Some(sampled_px), Some(size)) =
                                    (key, sampled, bounded)
                                {
                                    let uploaded_px = (u32::from(size.0), u32::from(size.1));
                                    let sampled_px = if stage.is_some() {
                                        desired_px
                                    } else {
                                        sampled_px
                                    };
                                    let content_px = if stage.is_some() {
                                        contain_rect(&raster, size)
                                    } else {
                                        Rect::new(0, 0, size.0, size.1)
                                    };
                                    placements.insert(
                                        key,
                                        PlacedImage {
                                            key,
                                            id,
                                            cell_box: place,
                                            available_cells: (cols, rows),
                                            visible_cells: stage.and_then(|s| s.visible_cells),
                                            uploaded_px,
                                            sampled_px,
                                            source_px,
                                            source_id: source_id.unwrap_or_else(|| {
                                                source_fingerprint(&raster, telemetry)
                                            }),
                                            fit,
                                            realized_fit: FitIntent::Contain,
                                            content_px,
                                            budget_limited: uploaded_px != desired_px,
                                            upload: if plan.is_upload_queued(id) {
                                                UploadDisposition::Queued
                                            } else {
                                                UploadDisposition::Reused
                                            },
                                        },
                                    );
                                    *last_placement = Some(key);
                                }
                                BoxRoute::Pixels { id }
                            }
                            BoxPlacement::Fallback(why) => {
                                node.children = fallback_cells();
                                BoxRoute::PlanFallback(why)
                            }
                        }
                    }
                }
            }
        };
        if let Some(key) = key {
            routes.insert(key, disposition);
        }
        report.boxes.push(disposition);
    }
    for child in &mut node.children {
        adapt_tree(
            child,
            route,
            metrics,
            color_cells,
            cache,
            plan,
            placements,
            routes,
            last_placement,
            report,
            telemetry,
            native_samples,
            max_upload_bytes,
        );
    }
}

fn place_native_sample(
    input: NativeSampleInput<'_>,
    plan: &mut KittyFramePlan,
    cache: &mut ImageCache,
    native_samples: &mut BTreeMap<u32, ResidentNativeSample>,
    telemetry: &mut Option<FrameTelemetry>,
    max_upload_bytes: usize,
) -> (BoxPlacement, Option<u64>) {
    let (cols, rows) = input.cells;
    // A dropped write, recycled wire id or missing entry must use the ordinary upload path.
    for sample in native_samples.values() {
        if sample.matches(&input) {
            if let Some(placement) = plan.place_resident(cache, sample.image, cols, rows) {
                return (placement, Some(sample.source_id));
            }
        }
    }

    let size = (u32::from(input.size.0), u32::from(input.size.1));
    let raster = match input.stage {
        Some(stage) => {
            if let Some(telemetry) = telemetry {
                telemetry.bake_calls += 1;
            }
            RgbaRaster::from_rgb(&compose_passthrough(
                input.master,
                stage,
                size,
                input.cells,
                true,
            ))
        }
        None => downscale_area(input.master, input.size.0, input.size.1),
    };
    let placement = plan.place(cache, &raster, cols, rows);
    if let BoxPlacement::Pixels { id, .. } = &placement {
        let source_id = source_fingerprint(input.master, telemetry);
        let input_bytes = input.master.pixels().len() * 4
            + input.stage.map_or(0, |stage| {
                stage.underlay.pixels().len() * 3
                    + stage
                        .native
                        .as_ref()
                        .map_or(0, |native| native.retained_bytes())
            });
        // Bound retained source bytes separately from the already bounded upload cache.
        // A source larger than the memo budget remains eligible for a bounded upload.
        if input_bytes <= max_upload_bytes {
            if let Some(image) = cache.resident(*id) {
                native_samples.insert(
                    *id,
                    ResidentNativeSample {
                        master: Arc::clone(input.master),
                        stage: input.stage.cloned(),
                        sample_size: input.size,
                        footprint_cells: input.cells,
                        image,
                        source_id,
                    },
                );
            }
        }
        return (placement, Some(source_id));
    }
    (placement, None)
}

fn raw_bytes((w, h): (u32, u32)) -> u64 {
    (u64::from(w) * u64::from(h)).saturating_mul(4)
}

fn source_fingerprint(raster: &RgbaRaster, telemetry: &mut Option<FrameTelemetry>) -> u64 {
    if let Some(telemetry) = telemetry {
        telemetry.bytes_hashed += 4 + raster.pixels().len() * 4;
    }
    content_hash(raster)
}

/// Largest uniformly scaled raster that meets both the byte and axis limits. Searching the
/// major axis preserves the aspect to one pixel of quantization, even for a one-pixel strip.
fn bounded_size((w, h): (u32, u32), max_bytes: usize) -> Option<(u16, u16)> {
    if w == 0 || h == 0 || max_bytes < 4 {
        return None;
    }
    let major = u64::from(w.max(h));
    let scaled = |n: u64| {
        (
            (u64::from(w) * n / major).max(1) as u32,
            (u64::from(h) * n / major).max(1) as u32,
        )
    };
    let mut low = 1;
    let mut high = major.min(u64::from(MAX_RASTER_DIMENSION));
    while low < high {
        let mid = (low + high).div_ceil(2);
        if raw_bytes(scaled(mid)) <= max_bytes as u64 {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let (width, height) = scaled(low);
    Some((width as u16, height as u16))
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

/// Bakes a straight-alpha master into an **opaque** raster that spans the body's **entire reserved
/// cell box** and shows the stage underlay through every pixel the figure does not cover — the
/// avatar's own transparent air AND the aspect-fit margins around it (seam #146 route C, the
/// default passthrough contract).
///
/// The returned image is the full reserved box at screen resolution
/// (`cols·cell_w × rows·cell_h` pixels, each axis clamped to [`MAX_RASTER_DIMENSION`]). Its
/// background is the stage underlay sampled at the stage's own half-block resolution — one sample
/// per cell across, two per cell down, exactly the adjacent pane's blockiness — across the box's
/// whole footprint `(origin, cols × 2·rows)` in underlay pixels, nearest-upscaled, and
/// **edge-clamped** so a sample that falls outside the underlay repeats the nearest edge pixel
/// rather than going black. The master is uniform contain-fit (no distortion), resampled to that
/// pixel rect and composited over the shimmer anchored at the box's top-left — so the figure stays
/// where the fit places it, every pixel it does not cover shows continuous stage shimmer, and the
/// result is fully opaque. The terminal scales this full-box image back onto the same `cols × rows`
/// cell grid 1:1, so there is no uncovered cell and no sub-cell letterbox. A fully opaque master
/// pixel stays the master; a soft edge is an exact straight-alpha blend over the shimmer.
///
/// `origin` is the body's resolved absolute top-left in cells (from the driver's own layout), so
/// the sampled phase matches where the terminal finally paints the cells; the seam does not step.
#[cfg(test)]
fn bake_passthrough(
    master: &RgbaRaster,
    bake: &StageBake,
    metrics: PhysicalMetrics,
    cols: u16,
    rows: u16,
    _fit: FitIntent,
) -> RgbaRaster {
    let (box_w, box_h) = bake_size(metrics, cols, rows);
    if box_w == 0 || box_h == 0 {
        return master.clone();
    }
    let composed = compose_passthrough(master, bake, (box_w, box_h), (cols, rows), true);
    RgbaRaster::from_rgb(&composed)
}

fn bake_size(metrics: PhysicalMetrics, cols: u16, rows: u16) -> (u32, u32) {
    let (cell_w, cell_h) = metrics.cell_px;
    (
        u32::from(cols) * u32::from(cell_w),
        u32::from(rows) * u32::from(cell_h),
    )
}

/// Samples the resolved Stage layer and the same contain-fit source into a destination lattice.
fn compose_passthrough(
    master: &RgbaRaster,
    bake: &StageBake,
    size: (u32, u32),
    cells: (u16, u16),
    native: bool,
) -> RgbRaster {
    let (cols, rows) = cells;
    let cap = u32::from(MAX_RASTER_DIMENSION);
    let (box_w, box_h) = (size.0.min(cap), size.1.min(cap));
    let underlay = bake.underlay.as_ref();
    let (uw, uh) = (i32::from(underlay.width()), i32::from(underlay.height()));
    // The box's footprint in underlay (half-block) pixels, anchored at the body's resolved
    // absolute top-left: `cols` across (1 px/cell), `2·rows` down (2 px/cell). `cols ≥ 1` and
    // `rows ≥ 1` here (otherwise `box_w`/`box_h` would be zero), so `fw ≥ 1` and `fh ≥ 2`.
    let (ox, oy) = (
        i32::from(bake.origin_cells.0),
        2 * i32::from(bake.origin_cells.1),
    );
    let fw = u32::from(cols);
    let fh = 2 * u32::from(rows);

    // Background: the stage underlay upscaled across the whole box. Each output column maps to one
    // underlay column (cell_w px wide) and each output row to one half-block underlay row, so the
    // box reproduces the pane's exact blockiness. An absolute sample past the underlay edge clamps
    // to the nearest edge pixel — never a black fallback, which is what leaked the old seam margin.
    let mut bg = RgbRaster::new(box_w as u16, box_h as u16);
    for y in 0..box_h {
        let fy = (u64::from(y) * u64::from(fh) / u64::from(box_h)).min(u64::from(fh - 1)) as i32;
        let sy = (oy + fy).clamp(0, (uh - 1).max(0));
        for x in 0..box_w {
            let fx =
                (u64::from(x) * u64::from(fw) / u64::from(box_w)).min(u64::from(fw - 1)) as i32;
            let sx = (ox + fx).clamp(0, (uw - 1).max(0));
            if let Some(native) = bake.native.as_ref().filter(|_| native) {
                let rgb = native.sample(
                    bake.origin_cells,
                    cells,
                    (x, y),
                    (box_w as u16, box_h as u16),
                );
                bg.set(x as i32, y as i32, rgb);
            } else if let Some(rgb) = underlay.get(sx, sy) {
                bg.set(x as i32, y as i32, rgb);
            }
        }
    }

    // Figure: largest rect matching the master's aspect that fits the box (uniform contain, no
    // distortion; cross-multiply, no floats), resampled to that pixel rect and composited over the
    // shimmer at the box's top-left. Its transparent pixels leave the shimmer showing; its soft
    // edges blend over it. An empty master contributes nothing, leaving a pure-shimmer box.
    let rect = contain_rect(master, (box_w as u16, box_h as u16));
    if !rect.is_empty() {
        let figure = downscale_area(master, rect.width, rect.height);
        composite_over(&mut bg, &figure, i32::from(rect.x), i32::from(rect.y));
    }
    bg
}

fn contain_rect(master: &RgbaRaster, (w, h): (u16, u16)) -> Rect {
    let (mw, mh) = (u32::from(master.width()), u32::from(master.height()));
    if mw == 0 || mh == 0 || w == 0 || h == 0 {
        return Rect::default();
    }
    let (w, h) = (u32::from(w), u32::from(h));
    let (content_w, content_h) = if w * mh <= h * mw {
        (w, (w * mh / mw).max(1))
    } else {
        ((h * mw / mh).max(1), h)
    };
    Rect::new(0, 0, content_w as u16, content_h as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bake_passthrough_shows_underlay_through_transparent_pixels_and_is_opaque() {
        // cell_px (10, 20); a 2×2 reserved box → a 20×40 full-box image. The 1:2 master fills it
        // (aspect match), so there is no margin; the box footprint is 2 underlay px across, 4 down,
        // anchored at (1, 2).
        let metrics = PhysicalMetrics::from_window_size((40, 80), (4, 4));
        assert_eq!(metrics.cell_px, (10, 20));
        // Underlay 8×8, every pixel distinct so a sample is identifiable.
        let mut underlay = RgbRaster::new(8, 8);
        for y in 0..8i32 {
            for x in 0..8i32 {
                underlay.set(x, y, (x as u8, y as u8, 7));
            }
        }
        // Master 10×20: left half fully transparent, right half opaque red. Contain-fit 2×
        // enlarged to 20×40, the transparent/opaque boundary lands at x = 10.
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
        let bake = StageBake::new(Arc::new(underlay), (1, 1));
        let out = bake_passthrough(&master, &bake, metrics, 2, 2, FitIntent::Contain);
        assert_eq!(
            (out.width(), out.height()),
            (20, 40),
            "the bake spans the full reserved box, not the master's own resolution"
        );
        // A transparent pixel carries the EXACT stage pixel the pane shows. Footprint ox=1, oy=2,
        // fw=2, fh=4 over a 20×40 box: fx = x/10, fy = y/10. px (0,0) → underlay (1,2);
        // px (0,39) → fy=3 → underlay (1,5); px (9,20) → fx=0, fy=2 → underlay (1,4). Opaque.
        assert_eq!(out.get(0, 0), Some([1, 2, 7, 255]));
        assert_eq!(out.get(0, 39), Some([1, 5, 7, 255]));
        assert_eq!(out.get(9, 20), Some([1, 4, 7, 255]));
        // An opaque master pixel stays the master; the underlay is not consulted.
        assert_eq!(out.get(19, 0), Some([220, 0, 0, 255]));
        assert_eq!(out.get(10, 39), Some([220, 0, 0, 255]));
        // Air reads as air AND the upload is fully opaque — no terminal alpha, no black box.
        assert!(
            out.pixels().iter().all(|p| p[3] == 255),
            "the passthrough bake is opaque everywhere",
        );
    }

    #[test]
    fn bake_passthrough_fills_the_aspect_margin_and_figure_air_with_underlay_never_black() {
        // The #146 rc.16 regression: a show-through body whose aspect does NOT match its reserved
        // box, so the contain-fit leaves a margin. cell_px (10, 10); a 4×2 reserved box → a 40×20
        // full-box image. A 1:2 master contain-fits to 10×20 at the top-left, leaving a 30-px-wide
        // margin on the right (x ∈ [10, 40)). Neither the margin NOR the figure's own transparent
        // air may be black — both must carry the stage underlay, continuous with the pane.
        let metrics = PhysicalMetrics::from_window_size((40, 40), (4, 4));
        assert_eq!(metrics.cell_px, (10, 10));
        // Underlay 4×4, every pixel a DISTINCT NON-ZERO colour (so "never black" is meaningful and
        // a wrong sample is detectable). It exactly covers the box footprint (4 across, 4 down).
        let mut underlay = RgbRaster::new(4, 4);
        for y in 0..4i32 {
            for x in 0..4i32 {
                underlay.set(x, y, (x as u8 + 1, y as u8 + 1, 100));
            }
        }
        // Master 10×20: the left 3 columns are transparent AIR, the rest opaque green.
        let mut master = RgbaRaster::new(10, 20);
        for y in 0..20 {
            for x in 0..10 {
                let px = if x < 3 {
                    [0, 0, 0, 0]
                } else {
                    [0, 200, 0, 255]
                };
                master.set(x, y, px);
            }
        }
        let bake = StageBake::new(Arc::new(underlay), (0, 0));
        let out = bake_passthrough(&master, &bake, metrics, 4, 2, FitIntent::Contain);
        assert_eq!((out.width(), out.height()), (40, 20), "full reserved box");
        // The figure's OWN transparent air shows the stage underlay, not black (fx = x/10,
        // fy = y/5): px (0,0) → underlay (0,0) = (1,1,100).
        assert_eq!(out.get(0, 0), Some([1, 1, 100, 255]));
        // The opaque figure is kept where the fit places it (x ∈ [3, 10)).
        assert_eq!(out.get(5, 0), Some([0, 200, 0, 255]));
        // Two margin corners carry the exact stage underlay, opaque.
        assert_eq!(out.get(10, 0), Some([2, 1, 100, 255]));
        assert_eq!(out.get(39, 19), Some([4, 4, 100, 255]));
        // The mandatory invariant: EVERY margin cell (x ≥ 10) carries a real underlay colour and
        // is opaque — NEVER the (0,0,0) that leaked the old seam.
        for y in 0..20i32 {
            for x in 10..40i32 {
                let p = out.get(x, y).expect("in-bounds");
                assert_eq!(p[3], 255, "margin pixel ({x},{y}) must be opaque");
                assert_ne!(
                    (p[0], p[1], p[2]),
                    (0, 0, 0),
                    "margin pixel ({x},{y}) must carry the stage underlay, never black"
                );
            }
        }
        assert!(
            out.pixels().iter().all(|p| p[3] == 255),
            "the full-box bake is opaque everywhere",
        );
    }

    #[test]
    fn bake_passthrough_edge_clamps_out_of_bounds_underlay_instead_of_painting_black() {
        // A body whose footprint reaches past the underlay: a 2×1 reserved box → a 20×10 box whose
        // footprint wants 2×2 underlay px, but the underlay is only 1×1. The out-of-bounds columns
        // and rows must CLAMP to the nearest edge pixel, never fall back to black.
        let metrics = PhysicalMetrics::from_window_size((20, 10), (2, 1));
        assert_eq!(metrics.cell_px, (10, 10));
        let mut underlay = RgbRaster::new(1, 1);
        underlay.set(0, 0, (9, 9, 9));
        let bake = StageBake::new(Arc::new(underlay), (0, 0));
        // Empty master → a pure-shimmer box, so every pixel is a (possibly clamped) underlay read.
        let empty = RgbaRaster::new(0, 0);
        let out = bake_passthrough(&empty, &bake, metrics, 2, 1, FitIntent::Contain);
        assert_eq!((out.width(), out.height()), (20, 10));
        // A pixel that REQUIRED clamping on both axes (fx=1, fy=1 are out of the 1×1 underlay).
        assert_eq!(out.get(19, 9), Some([9, 9, 9, 255]));
        assert!(
            out.pixels().iter().all(|p| *p == [9, 9, 9, 255]),
            "every pixel clamps to the single edge sample — no black fallback",
        );
    }

    #[test]
    fn bake_passthrough_empty_master_is_a_full_box_of_pure_shimmer() {
        // No figure → the whole reserved box is stage underlay, opaque, never black.
        let metrics = PhysicalMetrics::from_window_size((40, 80), (4, 4));
        let mut underlay = RgbRaster::new(8, 8);
        for y in 0..8i32 {
            for x in 0..8i32 {
                underlay.set(x, y, (x as u8 + 1, y as u8 + 1, 5));
            }
        }
        let bake = StageBake::new(Arc::new(underlay), (0, 0));
        let empty = RgbaRaster::new(0, 0);
        let out = bake_passthrough(&empty, &bake, metrics, 2, 2, FitIntent::Contain);
        assert_eq!((out.width(), out.height()), (20, 40), "full reserved box");
        assert_eq!(out.get(0, 0), Some([1, 1, 5, 255]));
        assert!(
            out.pixels()
                .iter()
                .all(|p| p[3] == 255 && (p[0], p[1], p[2]) != (0, 0, 0)),
            "pure shimmer: opaque everywhere, black nowhere",
        );
    }
}
