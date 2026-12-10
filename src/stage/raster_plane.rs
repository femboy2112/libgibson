//! Resolved RGB composition. All signed placement is in raster pixels.
use crate::raster::{composite_over, over_pixel, Rgb, RgbRaster, RgbaRaster, MAX_RASTER_DIMENSION};
use crate::ui::{Compiled, Key};
use crate::{layout, painter, Node, Rect, Surface};
use std::collections::BTreeMap;
use std::sync::Arc;

/// An anchor within the exact frame supplied for resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RasterAnchor {
    /// Explicit semantic identity, resolved using the same Compiled frame's join.
    Key(Key),
    /// Low-level unstable Node path. Re-resolve for every frame and structural edit.
    /// This is not semantic identity and does not follow an element after reorder.
    FramePath(Vec<usize>),
}

/// An immutable source anchored within the supplied layout.
/// Key identity remains with UiRuntime; low-level FramePath anchors are unstable.
#[derive(Debug, Clone)]
pub struct RasterPlane {
    /// Semantic Key, or an explicit frame-local low-level escape hatch.
    pub anchor: RasterAnchor,
    /// Straight-alpha source pixels. No scaling, re-cropping or cache is implicit.
    pub source: Arc<RgbaRaster>,
    /// Signed raster-pixel offset AFTER layout (one cell = 1x2 pixels).
    pub offset_px: (i32, i32),
    /// Higher paints later; equal values preserve input order.
    pub z: i32,
}

/// Aggregate admission limits. Repeated Arc sources count per plane, even offscreen.
#[derive(Debug, Clone, Copy)]
pub struct RasterLimits {
    /// Maximum number of planes.
    pub planes: usize,
    /// Maximum number of nodes inspected/cloned for layout.
    pub nodes: usize,
    /// Canvas pixels plus twice each source's pixels (source + scratch allowance).
    /// This bounds pixel storage/work for composition, not arbitrary Node callbacks.
    pub pixels: u64,
}

/// Explicit refusal: no partially composed result is returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RasterError {
    /// Zero or unsupported viewport, or underlay dimensions differ from 1x2 mapping.
    Viewport,
    /// Aggregate plane/node/pixel limit exceeded.
    Budget,
    /// Plane index has an invalid child-index path.
    MissingAnchor(usize),
    /// Existing Node layout rejected the tree.
    Layout(String),
    /// A signed pixel origin cannot be represented without overflow.
    Coordinate(usize),
}
impl std::fmt::Display for RasterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "raster resolution refused: {self:?}")
    }
}
impl std::error::Error for RasterError {}

/// One plane's source-to-painted mapping, before cell quantization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterPlacement {
    /// Input plane index (receipts are returned in paint order).
    pub plane: usize,
    /// Taffy-resolved allocation, before presentation offset.
    pub layout_rect: Rect,
    /// Viewport-relative signed raster origin after presentation offset.
    pub origin_px: (i32, i32),
    /// Actual painted half-open raster rectangle; empty means fully clipped.
    pub clip_px: Rect,
    /// Resolved layer ordering value.
    pub z: i32,
}

/// A single resolution, with no retained cache or terminal ownership.
#[derive(Debug, Clone)]
pub struct ResolvedRaster {
    /// Clone of the supplied tree after this call's layout. No callbacks are painted.
    pub layout: Node,
    /// Final RGB plane, suitable for pixel inspection.
    pub pixels: RgbRaster,
    /// Exactly one half-block realization of the final RGB plane.
    pub surface: Surface,
    /// Plane geometry in actual paint order, including fully clipped planes.
    pub placements: Vec<RasterPlacement>,
}

/// The opaque base and exact resolved lower planes before cell quantization.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NativeBackdrop {
    viewport: (u16, u16),
    base: RgbRaster,
    layers: Vec<(RasterPlacement, Arc<RgbaRaster>)>,
}

impl NativeBackdrop {
    pub(super) fn new(
        viewport: (u16, u16),
        base: &RgbRaster,
        planes: &[RasterPlane],
        placements: &[RasterPlacement],
    ) -> Self {
        Self {
            viewport,
            base: base.clone(),
            layers: placements
                .iter()
                .filter(|p| !p.clip_px.is_empty())
                .map(|p| (p.clone(), Arc::clone(&planes[p.plane].source)))
                .collect(),
        }
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        self.base.pixels().len() * 3
            + self
                .layers
                .iter()
                .map(|(_, src)| src.pixels().len() * 4)
                .sum::<usize>()
    }

    /// Sample at the centre of a destination pixel in the body's logical footprint. A dense
    /// base maps across the viewport and keeps its own raster above the half-block lattice.
    /// Lower planes retain the exact logical-pixel mapping and clips of the cell realization.
    pub(crate) fn sample(
        &self,
        origin: (u16, u16),
        cells: (u16, u16),
        point: (u32, u32),
        size: (u16, u16),
    ) -> Rgb {
        let coordinate = |origin: u32, extent: u32, point: u32, samples: u16, span: u32| {
            let denom = 2 * u64::from(samples);
            let coord = denom * u64::from(origin) + (2 * u64::from(point) + 1) * u64::from(extent);
            (coord.min(denom * u64::from(span) - 1), denom)
        };
        let (vw, vh) = (u32::from(self.viewport.0), 2 * u32::from(self.viewport.1));
        let (x, xd) = coordinate(u32::from(origin.0), u32::from(cells.0), point.0, size.0, vw);
        let (y, yd) = coordinate(
            2 * u32::from(origin.1),
            2 * u32::from(cells.1),
            point.1,
            size.1,
            vh,
        );
        let sx = (x * u64::from(self.base.width()) / (xd * u64::from(vw))) as i32;
        let sy = (y * u64::from(self.base.height()) / (yd * u64::from(vh))) as i32;
        let mut pixel = self.base.get(sx, sy).expect("bounded source coordinate");
        let (lx, ly) = ((x / xd) as u16, (y / yd) as u16);
        for (layer, source) in &self.layers {
            if layer.clip_px.contains(lx, ly) {
                let source_x = i32::from(lx) - layer.origin_px.0;
                let source_y = i32::from(ly) - layer.origin_px.1;
                if let Some(src) = source.get(source_x, source_y) {
                    pixel = over_pixel(pixel, src);
                }
            }
        }
        pixel
    }
}

/// Resolves layout, then composites RGBA planes over the actual opaque RGB underlay.
///
/// Viewport is in cells; underlay must be exactly `(width, 2*height)` pixels.
/// Anchor allocations and ancestor clips use existing Node/painter geometry.
/// Presentation offsets move the allocation after layout, leaving flow siblings
/// reserved in their original places. Source pixels are cropped to that moved
/// allocation and its ancestor clip; resize never scales the source.
///
/// Only RGB underlays are supported. Arbitrary text/Surface underlays are refused
/// by the type signature: there is no glyph-to-RGB inference or terminal alpha.
/// Paint semantic text ABOVE this plane using the existing painter/runtime.
/// This function adds no hit targets, input route, timer, cache or terminal owner.
/// Key anchors require [`resolve_compiled_raster`]; this raw-Node entry accepts
/// only frame-local paths. Limits and all anchor paths are checked before layout; caller callbacks remain
/// subject to the existing Node layout contract. Empty viewports are refused.
pub fn resolve_raster(
    root: &Node,
    viewport: (u16, u16),
    underlay: &RgbRaster,
    planes: &[RasterPlane],
    limits: RasterLimits,
) -> Result<ResolvedRaster, RasterError> {
    resolve_impl(root, None, viewport, underlay, planes, limits)
}

/// Resolves semantic Key anchors through this same frame's lowering geometry join.
///
/// Use before structurally editing `compiled.node`; such edits invalidate its
/// frame-local join. No previous-frame mapping or external identity table is used.
/// Noninteractive explicit keys are supported, including chrome/overlay wrappers.
///
/// ```
/// use gibson::{raster::{RgbRaster, RgbaRaster}, stage::*, ui::prelude::*};
/// use std::{sync::Arc, time::Duration};
/// let tree = column::<()>().key("presence").width(2).height(2);
/// let mut ui = UiRuntime::new(skins::SWISS_SIGNAL);
/// let frame = ui.frame(&tree, UiEnvironment { width: 2, height: 2,
///     ..Default::default() }, Duration::ZERO)?;
/// let plane = RasterPlane { anchor: RasterAnchor::Key(Key::named("presence")),
///     source: Arc::new(RgbaRaster::new(2, 4)), offset_px: (0, 1), z: 0 };
/// let resolved = resolve_compiled_raster(&frame, (2, 2), &RgbRaster::new(2, 4),
///     &[plane], RasterLimits { planes: 4, nodes: 32, pixels: 128 })?;
/// assert_eq!(resolved.placements[0].origin_px, (0, 1));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn resolve_compiled_raster<A>(
    compiled: &Compiled<A>,
    viewport: (u16, u16),
    underlay: &RgbRaster,
    planes: &[RasterPlane],
    limits: RasterLimits,
) -> Result<ResolvedRaster, RasterError> {
    resolve_impl(
        &compiled.node,
        Some(&compiled.geometry_paths),
        viewport,
        underlay,
        planes,
        limits,
    )
}

pub(super) fn path_for<'a>(
    planes: &'a [RasterPlane],
    keys: Option<&'a BTreeMap<Key, Vec<usize>>>,
    i: usize,
) -> Result<&'a [usize], RasterError> {
    match &planes[i].anchor {
        RasterAnchor::FramePath(path) => Ok(path),
        RasterAnchor::Key(key) => keys
            .and_then(|keys| keys.get(key))
            .map(Vec::as_slice)
            .ok_or(RasterError::MissingAnchor(i)),
    }
}

pub(super) fn admit(
    root: &Node,
    keys: Option<&BTreeMap<Key, Vec<usize>>>,
    viewport: (u16, u16),
    underlay: &RgbRaster,
    planes: &[RasterPlane],
    limits: RasterLimits,
) -> Result<(), RasterError> {
    let (w, h) = viewport;
    let ph = u32::from(h) * 2;
    if w == 0
        || h == 0
        || w > MAX_RASTER_DIMENSION
        || ph > u32::from(MAX_RASTER_DIMENSION)
        || underlay.width() != w
        || u32::from(underlay.height()) != ph
    {
        return Err(RasterError::Viewport);
    }
    if planes.len() > limits.planes {
        return Err(RasterError::Budget);
    }
    let mut charge = u64::from(w) * u64::from(ph);
    for (i, plane) in planes.iter().enumerate() {
        charge = charge
            .checked_add(2 * u64::from(plane.source.width()) * u64::from(plane.source.height()))
            .ok_or(RasterError::Budget)?;
        if charge > limits.pixels {
            return Err(RasterError::Budget);
        }
        let mut anchor = root;
        for &index in path_for(planes, keys, i)? {
            anchor = anchor
                .children
                .get(index)
                .ok_or(RasterError::MissingAnchor(i))?;
        }
    }
    if charge > limits.pixels {
        return Err(RasterError::Budget);
    }
    let mut stack = vec![root];
    let mut count = 0usize;
    while let Some(node) = stack.pop() {
        count += 1;
        if count > limits.nodes {
            return Err(RasterError::Budget);
        }
        // Bound the traversal stack too, before appending a wide child list.
        if node.children.len() > limits.nodes - count {
            return Err(RasterError::Budget);
        }
        stack.extend(&node.children);
    }
    Ok(())
}

pub(super) struct AnchorGeometry {
    pub rect: Rect,
    pub origin_px: (i64, i64),
    pub parent_clip: Rect,
}
pub(super) fn locate(
    root: &Node,
    path: &[usize],
    area: Rect,
    i: usize,
) -> Result<AnchorGeometry, RasterError> {
    let mut anchor = root;
    let mut parent_clip = area;
    let (mut ox, mut oy) = (0, 0);
    for &index in path {
        let visible = painter::visible_rect(anchor, parent_clip, ox, oy);
        parent_clip = painter::child_clip_rect(anchor, visible);
        let child = anchor
            .children
            .get(index)
            .ok_or(RasterError::MissingAnchor(i))?;
        (ox, oy) = painter::child_origin(anchor, child, ox, oy);
        anchor = child;
    }
    let r = anchor.computed_rect;
    let x = i64::from(r.x) + i64::from(ox);
    let y = 2 * (i64::from(r.y) + i64::from(oy));
    Ok(AnchorGeometry {
        rect: r,
        origin_px: (x, y),
        parent_clip,
    })
}

fn resolve_impl(
    root: &Node,
    keys: Option<&BTreeMap<Key, Vec<usize>>>,
    viewport: (u16, u16),
    underlay: &RgbRaster,
    planes: &[RasterPlane],
    limits: RasterLimits,
) -> Result<ResolvedRaster, RasterError> {
    admit(root, keys, viewport, underlay, planes, limits)?;
    let mut resolved = root.clone();
    layout::compute_layout(&mut resolved, viewport.0, viewport.1).map_err(RasterError::Layout)?;
    let (pixels, surface, placements) =
        compose_prepared(&resolved, keys, viewport, underlay, planes, None)?;
    Ok(ResolvedRaster {
        layout: resolved,
        pixels,
        surface,
        placements,
    })
}

pub(super) fn compose_prepared(
    resolved: &Node,
    keys: Option<&BTreeMap<Key, Vec<usize>>>,
    viewport: (u16, u16),
    underlay: &RgbRaster,
    planes: &[RasterPlane],
    poses: Option<&BTreeMap<Key, super::driver::PixelRect>>,
) -> Result<(RgbRaster, Surface, Vec<RasterPlacement>), RasterError> {
    let area = Rect::new(0, 0, viewport.0, viewport.1);
    let mut placements = Vec::with_capacity(planes.len());
    for (i, plane) in planes.iter().enumerate() {
        let g = locate(resolved, path_for(planes, keys, i)?, area, i)?;
        let pose = if let RasterAnchor::Key(key) = &plane.anchor {
            poses.and_then(|p| p.get(key)).copied()
        } else {
            None
        };
        let (bx, by, bw, bh) = match pose {
            Some(p) => (i64::from(p.x), i64::from(p.y), p.width, p.height),
            None => (
                g.origin_px.0,
                g.origin_px.1,
                u32::from(g.rect.width),
                2 * u32::from(g.rect.height),
            ),
        };
        let x = bx + i64::from(plane.offset_px.0);
        let y = by + i64::from(plane.offset_px.1);
        let origin = (
            i32::try_from(x).map_err(|_| RasterError::Coordinate(i))?,
            i32::try_from(y).map_err(|_| RasterError::Coordinate(i))?,
        );
        let clip = g.parent_clip;
        let x0 = x.max(i64::from(clip.x));
        let y0 = y.max(2 * i64::from(clip.y));
        let x1 = (x + i64::from(bw.min(u32::from(plane.source.width()))))
            .min(i64::from(clip.x) + i64::from(clip.width));
        let y1 = (y + i64::from(bh.min(u32::from(plane.source.height()))))
            .min(2 * (i64::from(clip.y) + i64::from(clip.height)));
        let clip_px = if x1 <= x0 || y1 <= y0 {
            Rect::default()
        } else {
            Rect::new(x0 as u16, y0 as u16, (x1 - x0) as u16, (y1 - y0) as u16)
        };
        placements.push(RasterPlacement {
            plane: i,
            layout_rect: g.rect,
            origin_px: origin,
            clip_px,
            z: plane.z,
        });
    }
    placements.sort_by_key(|p| p.z);
    let mut pixels = underlay.clone();
    for placement in &placements {
        let clip = placement.clip_px;
        if clip.width == 0 || clip.height == 0 {
            continue;
        }
        let mut scratch = RgbRaster::new(clip.width, clip.height);
        for y in 0..clip.height {
            for x in 0..clip.width {
                scratch.set(
                    i32::from(x),
                    i32::from(y),
                    pixels
                        .get(i32::from(clip.x + x), i32::from(clip.y + y))
                        .unwrap(),
                );
            }
        }
        // Overlap ensures the relative origin lies within bounded source dimensions.
        composite_over(
            &mut scratch,
            &planes[placement.plane].source,
            (i64::from(placement.origin_px.0) - i64::from(clip.x)) as i32,
            (i64::from(placement.origin_px.1) - i64::from(clip.y)) as i32,
        );
        for y in 0..clip.height {
            for x in 0..clip.width {
                pixels.set(
                    i32::from(clip.x + x),
                    i32::from(clip.y + y),
                    scratch.get(i32::from(x), i32::from(y)).unwrap(),
                );
            }
        }
    }
    let surface = pixels.to_surface();
    Ok((pixels, surface, placements))
}
