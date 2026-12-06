//! Physical placement of a keyed body into the measured terminal rectangle — the M4 living-stage
//! lane of the kitty graphics route (seam `femboy2112/libgibson#146`). Headless: these drive the
//! [`TerminalGraphicsAdapter`] directly and set [`PhysicalMetrics`] by hand, so no real terminal
//! or `window_size` syscall is involved.
//!
//! Proven here (the branch gate for the visual build):
//! - [`PhysicalMetrics::from_window_size`] derives pixels-per-cell and flags a degenerate
//!   (zero-axis) metric;
//! - a keyed body with no usable metric degrades to its **cell fallback** via
//!   [`BoxFallback::NoMetrics`] — the truthful MATE path, never a blank box;
//! - a keyed body with a usable metric is **aspect-fit** into the measured rectangle, and the
//!   [`PlacedImage`] readback reports the master it uploaded and the rectangle it is sampled to;
//! - a resize (changed metric, same raster) **re-places without re-uploading** — a cache hit;
//! - a keyless pixel box is **unchanged** by the seam: it ignores metrics and carries no readback.

use gibson::graphics::adapter::{BoxRoute, PlacedImage, TerminalGraphicsAdapter};
use gibson::graphics::frame::BoxFallback;
use gibson::graphics::kitty::{placeholder_cells, PLACEHOLDER};
use gibson::graphics::metrics::PhysicalMetrics;
use gibson::node::{Node, PixelSource};
use gibson::raster::RgbaRaster;
use gibson::stage::map_actions;
use gibson::ui::prelude::*; // brings pixel_image + pixel_image_keyed (element::*)
use gibson::ui::Compiled;
use gibson::{Capability, ColorDepth, FitIntent, ImageKey, NodeKind};
use std::sync::Arc;
use std::time::Duration;

const TRANSMIT_APC: &[u8] = b"\x1b_Ga=t";
const PLACE_APC: &[u8] = b"\x1b_Ga=p";

/// The approved master body dimensions (portrait, aspect 384:672 = 4:7).
const MASTER_W: u16 = 384;
const MASTER_H: u16 = 672;

/// A deterministic `w x h` RGBA raster (a simple gradient). Opaque; content is irrelevant to the
/// placement geometry, only its dimensions and byte-identity are.
fn body(w: u16, h: u16) -> Arc<RgbaRaster> {
    let mut px = Vec::with_capacity(usize::from(w) * usize::from(h));
    for y in 0..h {
        for x in 0..w {
            px.push([(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8, 255]);
        }
    }
    Arc::new(RgbaRaster::from_pixels(w, h, px).expect("valid synthetic raster"))
}

/// Lower a single keyed `pixel_image` of `source` into a 40x12-cell box on an 80x24 frame.
fn compile_keyed(source: &Arc<RgbaRaster>, key: ImageKey, fit: FitIntent) -> Compiled<()> {
    let tree = column::<()>().width(80).height(24).child(pixel_image_keyed(
        Arc::clone(source),
        (40, 12),
        key,
        fit,
    ));
    let mut ui: UiRuntime<()> = UiRuntime::new(skins::SWISS_SIGNAL);
    ui.frame(
        &tree,
        UiEnvironment {
            width: 80,
            height: 24,
            ..Default::default()
        },
        Duration::ZERO,
    )
    .expect("compile frame")
}

/// Lower a single keyless `pixel_image` (today's cell-space path) into the same box.
fn compile_keyless(source: &Arc<RgbaRaster>) -> Compiled<()> {
    let tree = column::<()>()
        .width(80)
        .height(24)
        .child(pixel_image(Arc::clone(source), (40, 12)));
    let mut ui: UiRuntime<()> = UiRuntime::new(skins::SWISS_SIGNAL);
    ui.frame(
        &tree,
        UiEnvironment {
            width: 80,
            height: 24,
            ..Default::default()
        },
        Duration::ZERO,
    )
    .expect("compile frame")
}

/// Run one pixel-route adapt with the given metric already set, returning the report.
fn adapt_pixels(
    adapter: &mut TerminalGraphicsAdapter,
    node: &mut Node,
) -> gibson::graphics::adapter::RouteReport {
    adapter.adapt(
        node,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    )
}

/// The node in the tree that still carries the (never-removed) `pixel_source`.
fn pixel_box(node: &Node) -> Option<&Node> {
    if node.pixel_source.is_some() {
        return Some(node);
    }
    node.children.iter().find_map(pixel_box)
}

fn has_transmit(bytes: &[u8]) -> bool {
    bytes.windows(TRANSMIT_APC.len()).any(|w| w == TRANSMIT_APC)
}

/// Whether any raster in the subtree carries a kitty placeholder in its top-left cell (i.e. the
/// box was routed to pixels rather than kept as cell art).
fn has_placeholder(node: &Node) -> bool {
    if let NodeKind::Raster { surface } = &node.kind {
        if surface
            .get(0, 0)
            .and_then(|c| c.glyph.grapheme.chars().next())
            == Some(PLACEHOLDER)
        {
            return true;
        }
    }
    node.children.iter().any(has_placeholder)
}

// -------------------------------------------------------------------------------------------------
// 1. The metric itself: pixels-per-cell and the degenerate (zero-axis) flag.
// -------------------------------------------------------------------------------------------------

#[test]
fn physical_metrics_derives_cell_px_and_flags_zero_axis() {
    // A reported pixel size and cell grid give floored pixels-per-cell.
    let m = PhysicalMetrics::from_window_size((960, 576), (80, 24));
    assert_eq!(m.cell_px, (12, 24));
    assert!(!m.is_degenerate(), "a fully-reported metric is usable");

    // A terminal that reports cells but no pixel size (the common MATE case) is degenerate.
    let no_px = PhysicalMetrics::from_window_size((0, 0), (80, 24));
    assert_eq!(no_px.cell_px, (0, 0));
    assert!(no_px.is_degenerate(), "zero pixel size is not placeable");

    // A single zero axis anywhere is enough to be degenerate (guards the division, too).
    assert!(PhysicalMetrics::from_window_size((960, 0), (80, 24)).is_degenerate());
    assert!(PhysicalMetrics::from_window_size((960, 576), (0, 24)).is_degenerate());
    assert!(PhysicalMetrics::from_window_size((960, 576), (80, 0)).is_degenerate());
}

// -------------------------------------------------------------------------------------------------
// 2. Truthful fallback: a keyed body with no usable metric keeps its cell art (not a blank box).
// -------------------------------------------------------------------------------------------------

#[test]
fn keyed_body_with_no_metric_falls_back_to_cells_not_blank() {
    for metric in [
        None,
        Some(PhysicalMetrics::from_window_size((0, 0), (80, 24))),
    ] {
        let source = body(MASTER_W, MASTER_H);
        let mut compiled = compile_keyed(&source, ImageKey(1), FitIntent::Contain);
        let mut adapter = TerminalGraphicsAdapter::new();
        adapter.set_physical_metrics(metric);

        let report = adapt_pixels(&mut adapter, &mut compiled.node);
        let bytes = adapter.take_graphics();

        assert_eq!(
            report.boxes,
            vec![BoxRoute::PlanFallback(BoxFallback::NoMetrics)],
            "a keyed body with metric {metric:?} must route to NoMetrics",
        );
        assert!(bytes.is_empty(), "NoMetrics must queue no graphics bytes");
        assert!(adapter.last_placement().is_none(), "no body was placed");

        // The box kept its cell fallback — the MATE path, which is the lowered cell art, NOT a
        // blank box and NOT a kitty placeholder. (Node has no PartialEq, so compare by the
        // observable shape: the restored children match the fallback's count, are non-empty, and
        // carry no placeholder.)
        let the_box = pixel_box(&compiled.node).expect("pixel_source survives on the tree");
        let fallback_len = the_box.pixel_source.as_ref().unwrap().fallback.len();
        assert!(fallback_len > 0, "there is a real cell fallback to keep");
        assert!(!the_box.children.is_empty(), "the box is not blank");
        assert_eq!(
            the_box.children.len(),
            fallback_len,
            "NoMetrics restored the cell fallback as the box's children",
        );
        assert!(
            !has_placeholder(the_box),
            "the fallback is cell art, never a kitty placeholder",
        );
    }
}

// -------------------------------------------------------------------------------------------------
// 3. Aspect fit + readback: the 384x672 master is fitted into the measured rectangle, uniformly.
// -------------------------------------------------------------------------------------------------

#[test]
fn keyed_body_aspect_fits_master_and_reports_placement() {
    let source = body(MASTER_W, MASTER_H);
    let mut compiled = compile_keyed(&source, ImageKey(42), FitIntent::Contain);
    let mut adapter = TerminalGraphicsAdapter::new();

    // 80x24 cells over 960x576 px => 12x24 px per cell. The box is 40x12 cells = 480x288 px; the
    // portrait master (384x672) is height-bound there, so it letterboxes horizontally.
    adapter.set_physical_metrics(Some(PhysicalMetrics::from_window_size(
        (960, 576),
        (80, 24),
    )));

    let report = adapt_pixels(&mut adapter, &mut compiled.node);
    let id = match report.boxes.as_slice() {
        [BoxRoute::Pixels { id }] => *id,
        other => panic!("expected one pixel box, got {other:?}"),
    };
    assert_ne!(id, 0);

    let placed: PlacedImage = adapter.last_placement().expect("a keyed body was placed");
    assert_eq!(placed.key, ImageKey(42));
    assert_eq!(placed.id, id, "readback id matches the route report");
    assert_eq!(placed.fit, FitIntent::Contain);
    assert_eq!(
        placed.available_cells,
        (40, 12),
        "the box the layout offered"
    );

    // Uploaded size is the master itself (uploaded once, scaled terminal-side).
    assert_eq!(
        placed.uploaded_px,
        (u32::from(MASTER_W), u32::from(MASTER_H)),
        "uploaded_size == master",
    );

    // Aspect fit: height-bound to the 12-row box; width shrinks to preserve the 4:7 aspect.
    //   disp_w = avail_h * img_w / img_h = 288 * 384 / 672 = 164 px -> round(164/12) = 14 cols
    //   disp_h = avail_h = 288 px                                   -> round(288/24) = 12 rows
    assert_eq!(placed.cell_box, (14, 12), "aspect-fit placeholder grid");
    assert!(
        placed.cell_box.0 < placed.available_cells.0,
        "letterboxed horizontally (did not fill the 40-col box)",
    );
    assert_eq!(
        placed.cell_box.1, placed.available_cells.1,
        "filled the height"
    );

    // sampled_size == the pixel rectangle the terminal samples to = cell_box * cell_px.
    assert_eq!(
        placed.sampled_px,
        (14 * 12, 12 * 24),
        "sampled_size == rect"
    );

    // placement(key) is the same record.
    assert_eq!(adapter.placement(ImageKey(42)), Some(placed));
}

// -------------------------------------------------------------------------------------------------
// 4. Resize is a cache hit: a changed metric re-places the SAME raster without re-uploading.
// -------------------------------------------------------------------------------------------------

#[test]
fn resize_re_places_without_re_uploading() {
    let source = body(MASTER_W, MASTER_H);
    let mut adapter = TerminalGraphicsAdapter::new();

    // Frame 1: 12x24 px cells -> cell_box 14x12. Uploads + places, then confirm the write.
    adapter.set_physical_metrics(Some(PhysicalMetrics::from_window_size(
        (960, 576),
        (80, 24),
    )));
    let mut f1 = compile_keyed(&source, ImageKey(7), FitIntent::Contain);
    adapt_pixels(&mut adapter, &mut f1.node);
    let bytes1 = adapter.take_graphics();
    assert!(has_transmit(&bytes1), "first frame uploads the master");
    let placed1 = adapter.last_placement().expect("placed on frame 1");
    assert_eq!(placed1.cell_box, (14, 12));
    adapter.commit();

    // Frame 2: a "resize"/zoom to 20x20 px cells -> a DIFFERENT cell_box, same raster bytes.
    //   disp_w = 240 * 384 / 672 = 137 px -> round(137/20) = 7 cols; disp_h = 240 -> 12 rows.
    adapter.set_physical_metrics(Some(PhysicalMetrics::from_window_size(
        (1600, 480),
        (80, 24),
    )));
    let mut f2 = compile_keyed(&source, ImageKey(7), FitIntent::Contain);
    adapt_pixels(&mut adapter, &mut f2.node);
    let bytes2 = adapter.take_graphics();

    assert!(
        !has_transmit(&bytes2),
        "the resize must NOT re-upload the master (content-hash cache hit)",
    );
    assert!(
        bytes2.windows(PLACE_APC.len()).any(|w| w == PLACE_APC),
        "but it DOES re-place at the new cell box",
    );
    let placed2 = adapter.last_placement().expect("placed on frame 2");
    assert_eq!(placed2.cell_box, (7, 12), "reflowed to the new metric");
    assert_ne!(
        placed2.cell_box, placed1.cell_box,
        "the resize actually changed the placement",
    );
    assert_eq!(
        placed2.uploaded_px, placed1.uploaded_px,
        "same master across the resize",
    );
    assert_eq!(placed2.sampled_px, (7 * 20, 12 * 20));
    adapter.commit();
}

// -------------------------------------------------------------------------------------------------
// 5. Keyless is unchanged: a plain pixel box ignores metrics and carries no readback.
// -------------------------------------------------------------------------------------------------

#[test]
fn keyless_box_ignores_metrics_and_has_no_readback() {
    let source = body(64, 48);
    let mut compiled = compile_keyless(&source);
    let mut adapter = TerminalGraphicsAdapter::new();
    // Metrics are present and perfectly usable — a keyless box must still ignore them.
    adapter.set_physical_metrics(Some(PhysicalMetrics::from_window_size(
        (960, 576),
        (80, 24),
    )));

    let report = adapt_pixels(&mut adapter, &mut compiled.node);
    let id = match report.boxes.as_slice() {
        [BoxRoute::Pixels { id }] => *id,
        other => panic!("expected one keyless pixel box, got {other:?}"),
    };
    assert_ne!(id, 0);

    // No physical readback for a keyless box.
    assert!(
        adapter.last_placement().is_none(),
        "a keyless box produces no PlacedImage",
    );

    // It was placed at the lowered cell box (40x12) verbatim — metrics did not reshape it.
    let the_box = pixel_box(&compiled.node).expect("pixel_source on the tree");
    let placeholder = the_box
        .children
        .iter()
        .find_map(|c| match &c.kind {
            gibson::NodeKind::Raster { surface } => Some(surface),
            _ => None,
        })
        .expect("placeholder raster present");
    let dims = placeholder.area();
    assert_eq!(
        (dims.width, dims.height),
        (40, 12),
        "keyless box keeps its lowered cell dimensions",
    );
}

// -------------------------------------------------------------------------------------------------
// 7b. map_actions preserves the keyed-image seam fields (W1 regression guard).
// A dropped struct field compiles clean, so this is pinned by a test, not left to the compiler:
// a keyed body remapped A->B through `map_actions` must keep image_key + image_fit and still
// physically place. (The gap the build caught at src/stage.rs:65.)
// -------------------------------------------------------------------------------------------------

#[test]
fn keyed_body_survives_map_actions() {
    let source = body(MASTER_W, MASTER_H);
    // A keyed body in an Element<u8> tree, then remap the whole subtree's actions u8 -> u16.
    let tree_a = column::<u8>().width(80).height(24).child(pixel_image_keyed(
        Arc::clone(&source),
        (40, 12),
        ImageKey(55),
        FitIntent::Cover,
    ));
    let tree_b: gibson::ui::Element<u16> = map_actions(tree_a, u16::from);

    let mut ui: UiRuntime<u16> = UiRuntime::new(skins::SWISS_SIGNAL);
    let mut compiled = ui
        .frame(
            &tree_b,
            UiEnvironment {
                width: 80,
                height: 24,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .expect("compile frame");

    let mut adapter = TerminalGraphicsAdapter::new();
    adapter.set_physical_metrics(Some(PhysicalMetrics::from_window_size(
        (960, 576),
        (80, 24),
    )));
    adapt_pixels(&mut adapter, &mut compiled.node);

    // If map_actions had dropped image_key, the lowered PixelSource would be keyless -> no
    // placement record. Both fields must arrive intact.
    let placed = adapter
        .last_placement()
        .expect("keyed body still physically places after map_actions");
    assert_eq!(placed.key, ImageKey(55), "image_key survived map_actions");
    assert_eq!(
        placed.fit,
        FitIntent::Cover,
        "image_fit survived map_actions",
    );
}

// -------------------------------------------------------------------------------------------------
// 6. The PixelSource seam fields round-trip through lowering (key + fit reach the adapter).
// -------------------------------------------------------------------------------------------------

#[test]
fn keyed_fit_intent_round_trips_into_placement() {
    // A PortraitCrop intent is carried verbatim into the readback even though, under the default
    // terminal-side fit, it currently realizes as an aspect-preserving contain (no distortion).
    let source = body(MASTER_W, MASTER_H);
    let focus = (0.5, 0.25);
    let mut compiled = compile_keyed(&source, ImageKey(9), FitIntent::PortraitCrop { focus });
    let mut adapter = TerminalGraphicsAdapter::new();
    adapter.set_physical_metrics(Some(PhysicalMetrics::from_window_size(
        (960, 576),
        (80, 24),
    )));

    adapt_pixels(&mut adapter, &mut compiled.node);
    let placed = adapter.last_placement().expect("placed");
    assert_eq!(placed.fit, FitIntent::PortraitCrop { focus });

    // Sanity: the lowered PixelSource really carries the key/fit the constructor set.
    let ps: &PixelSource = pixel_box(&compiled.node)
        .and_then(|n| n.pixel_source.as_ref())
        .expect("pixel_source present");
    assert_eq!(ps.key, Some(ImageKey(9)));
    assert_eq!(ps.fit, FitIntent::PortraitCrop { focus });
}

// -------------------------------------------------------------------------------------------------
// 8. Background (seam #146 black-box fix): a straight-alpha body composites over the terminal
//    default (black on a bare terminal) unless the box carries a background. With a background the
//    placeholder cells AND the aspect-fit letterbox margins carry it; WITHOUT one the emitted
//    pixel surface is byte-identical to the pre-seam placeholder cells (no regression).
// -------------------------------------------------------------------------------------------------

/// The stage background Minerva passes into `.background()` for the avatar (#100A1D).
const STAGE_BG: gibson::cell::Color = gibson::cell::Color::Rgb(0x10, 0x0A, 0x1D);

fn metric_960x576() -> PhysicalMetrics {
    PhysicalMetrics::from_window_size((960, 576), (80, 24))
}

/// A keyed `pixel_image` with a background, lowered into the 40x12 box on an 80x24 frame.
fn compile_keyed_bg(
    source: &Arc<RgbaRaster>,
    key: ImageKey,
    fit: FitIntent,
    bg: gibson::cell::Color,
) -> Compiled<()> {
    let tree = column::<()>()
        .width(80)
        .height(24)
        .child(pixel_image_keyed(Arc::clone(source), (40, 12), key, fit).background(bg));
    let mut ui: UiRuntime<()> = UiRuntime::new(skins::SWISS_SIGNAL);
    ui.frame(
        &tree,
        UiEnvironment {
            width: 80,
            height: 24,
            ..Default::default()
        },
        Duration::ZERO,
    )
    .expect("compile frame")
}

/// The raster surface the adapter placed the (single) pixel box into.
fn placed_surface(node: &Node) -> &gibson::surface::Surface {
    pixel_box(node)
        .expect("pixel_source on the tree")
        .children
        .iter()
        .find_map(|c| match &c.kind {
            NodeKind::Raster { surface } => Some(surface.as_ref()),
            _ => None,
        })
        .expect("a placed raster surface")
}

#[test]
fn keyed_body_background_paints_placeholder_cells_and_letterbox_margins() {
    let source = body(MASTER_W, MASTER_H);
    let mut compiled = compile_keyed_bg(&source, ImageKey(100), FitIntent::Contain, STAGE_BG);
    let mut adapter = TerminalGraphicsAdapter::new();
    adapter.set_physical_metrics(Some(metric_960x576()));

    adapt_pixels(&mut adapter, &mut compiled.node);
    let placed = adapter.last_placement().expect("placed");
    // Same geometry as the no-background case: a 14x12 body fitted inside the 40x12 reserved box.
    assert_eq!(placed.cell_box, (14, 12));
    assert_eq!(placed.available_cells, (40, 12));

    let surface = placed_surface(&compiled.node);
    // With a background the placed surface is the WHOLE reserved box (40x12), so the letterbox
    // margins exist as real cells that can carry the background.
    assert_eq!(
        (surface.width, surface.height),
        (40, 12),
        "the reserved box is filled, not just the fitted 14x12 grid",
    );

    // (i) Every placeholder cell carries bg = c, and still carries the image id in fg (the
    //     background never disturbs the id the terminal reads from the cell colour).
    let want_fg = gibson::cell::Color::Rgb(
        (placed.id >> 16) as u8,
        (placed.id >> 8) as u8,
        placed.id as u8,
    );
    let mut placeholder_cells_seen = 0u32;
    for y in 0..surface.height {
        for x in 0..surface.width {
            let cell = surface.get(x, y).expect("cell in range");
            if cell.glyph.grapheme.starts_with(PLACEHOLDER) {
                placeholder_cells_seen += 1;
                assert_eq!(
                    cell.style.bg,
                    Some(STAGE_BG),
                    "placeholder cell at ({x},{y}) carries the background",
                );
                assert_eq!(
                    cell.style.fg,
                    Some(want_fg),
                    "placeholder cell at ({x},{y}) keeps the image id in fg",
                );
            }
        }
    }
    assert_eq!(
        placeholder_cells_seen,
        14 * 12,
        "the whole 14x12 fitted body is placeholder cells",
    );

    // (ii) The body sits at the TOP-LEFT (GOD geometry ruling: a background changes only the
    //      colour behind the body, never its position — the top-left origin is where the
    //      background-free / approved-composition render puts it). So the 14-wide body occupies
    //      columns 0..14 and the right margin is columns 14..40; both the body cells and the
    //      margin cells carry the background.
    let corner = surface.get(0, 0).expect("corner cell");
    assert!(
        corner.glyph.grapheme.starts_with(PLACEHOLDER),
        "the body is at the top-left origin (unmoved by the background)",
    );
    assert_eq!(
        corner.style.bg,
        Some(STAGE_BG),
        "the top-left body cell carries the background",
    );

    let last_body_col = surface.get(13, 0).expect("last fitted column");
    assert!(
        last_body_col.glyph.grapheme.starts_with(PLACEHOLDER),
        "column 13 is still the body (the fitted block is 14 wide)",
    );

    // The right margin (column 14 onward) is blank cells carrying the background, not placeholders.
    for x in [14u16, 39] {
        let margin = surface.get(x, 0).expect("right-margin cell");
        assert!(
            !margin.glyph.grapheme.starts_with(PLACEHOLDER),
            "column {x} is a right-margin cell, not part of the body",
        );
        assert_eq!(
            margin.style.bg,
            Some(STAGE_BG),
            "the right-margin cell at column {x} carries the background, not the terminal default",
        );
    }
}

#[test]
fn keyed_body_without_background_is_byte_identical_to_the_plan_cells() {
    let source = body(MASTER_W, MASTER_H);
    let mut compiled = compile_keyed(&source, ImageKey(101), FitIntent::Contain);
    let mut adapter = TerminalGraphicsAdapter::new();
    adapter.set_physical_metrics(Some(metric_960x576()));

    adapt_pixels(&mut adapter, &mut compiled.node);
    let placed = adapter.last_placement().expect("placed");
    assert_eq!(placed.cell_box, (14, 12));

    // With NO background set, the placed surface is EXACTLY the plan's background-free placeholder
    // cells — the 14x12 fitted grid at full size, no reserved-box fill, no bg on any cell. This is
    // the whole no-regression promise: an existing consumer that never calls `.background()` emits
    // byte-for-byte the pre-seam pixel surface.
    let surface = placed_surface(&compiled.node);
    let expected = placeholder_cells(placed.id, placed.cell_box.0, placed.cell_box.1, None);
    assert_eq!(
        *surface, expected,
        "the no-background pixel surface is unchanged by the background seam",
    );
}
