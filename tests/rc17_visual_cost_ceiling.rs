//! Keyed and keyless upload ceilings. The Stage/alpha path has its own destination witness.

use gibson::graphics::adapter::{BoxRoute, PlacedImage, RouteReport, TerminalGraphicsAdapter};
use gibson::graphics::frame::BoxFallback;
use gibson::graphics::metrics::PhysicalMetrics;
use gibson::node::Node;
use gibson::raster::RgbaRaster;
use gibson::ui::prelude::*;
use gibson::ui::Compiled;
use gibson::{Capability, ColorDepth, FitIntent, ImageKey};
use std::sync::Arc;
use std::time::Duration;

#[path = "common/rc17_scene_controls.rs"]
mod controls;
use controls::fine_pair;

/// The default upload ceiling (`CacheLimits::default().max_upload_bytes`).
const CEILING: usize = 4 * 1024 * 1024;

fn raw_bytes(w: u16, h: u16) -> usize {
    usize::from(w) * usize::from(h) * 4
}

/// A deterministic opaque `w × h` master.
fn opaque(w: u16, h: u16) -> Arc<RgbaRaster> {
    let mut px = Vec::with_capacity(usize::from(w) * usize::from(h));
    for y in 0..h {
        for x in 0..w {
            px.push([(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8, 255]);
        }
    }
    Arc::new(RgbaRaster::from_pixels(w, h, px).expect("valid master"))
}

/// Lower a single keyed `pixel_image` of `source` into a `cells` box on an 80×48 frame.
fn compile_box(
    source: &Arc<RgbaRaster>,
    cells: (u16, u16),
    key: ImageKey,
    fit: FitIntent,
) -> Compiled<()> {
    let tree = column::<()>().width(80).height(48).child(pixel_image_keyed(
        Arc::clone(source),
        cells,
        key,
        fit,
    ));
    let mut ui: UiRuntime<()> = UiRuntime::new(skins::SWISS_SIGNAL);
    ui.frame(
        &tree,
        UiEnvironment {
            width: 80,
            height: 48,
            ..Default::default()
        },
        Duration::ZERO,
    )
    .expect("compile frame")
}

fn adapt(adapter: &mut TerminalGraphicsAdapter, node: &mut Node) -> RouteReport {
    adapter.adapt(
        node,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    )
}

/// 16×32 px/cell on an 80×48 frame — the high-DPI metric that pushes a 64×40 full box over 4 MiB.
fn metric_16x32() -> PhysicalMetrics {
    PhysicalMetrics::from_window_size((80 * 16, 48 * 32), (80, 48))
}
/// 8×16 px/cell on an 80×48 frame — the metric that keeps the same box under the ceiling.
fn metric_8x16() -> PhysicalMetrics {
    PhysicalMetrics::from_window_size((80 * 8, 48 * 16), (80, 48))
}

// -------------------------------------------------------------------------------------------------
// The upload ceiling: today's cliff (characterization) and its positive control.
// -------------------------------------------------------------------------------------------------

#[test]
fn over_ceiling_keyless_body_is_refused_and_keeps_cell_fallback() {
    // 64×40 box at 16×32 px/cell = 1024×1280 px = 5,242,880 B > 4 MiB.
    let master = opaque(1024, 1280);
    assert!(
        raw_bytes(master.width(), master.height()) > CEILING,
        "arithmetic: over the ceiling"
    );

    let mut c = compile_box(&master, (64, 40), ImageKey(1), FitIntent::Contain);
    // Legacy keyless pixel boxes retain full-content upload semantics.
    c.node.children[0]
        .pixel_source
        .as_mut()
        .expect("image source")
        .key = None;
    let mut a = TerminalGraphicsAdapter::new();
    a.set_physical_metrics(Some(metric_16x32()));

    let report = adapt(&mut a, &mut c.node);
    let bytes = a.take_graphics();

    assert_eq!(
        report.boxes,
        vec![BoxRoute::PlanFallback(BoxFallback::Refused)],
        "an over-ceiling master is refused by ImageCache::ensure → PlanFallback(Refused)",
    );
    assert!(bytes.is_empty(), "a refused body queues no graphics bytes");
    assert!(a.last_placement().is_none(), "nothing was placed as pixels");
}

#[test]
fn under_ceiling_body_places_as_pixels() {
    // Same 64×40 box at 8×16 px/cell = 512×640 px = 1,310,720 B < 4 MiB.
    let master = opaque(512, 640);
    assert!(
        raw_bytes(master.width(), master.height()) < CEILING,
        "arithmetic: under the ceiling"
    );

    let mut c = compile_box(&master, (64, 40), ImageKey(2), FitIntent::Contain);
    let mut a = TerminalGraphicsAdapter::new();
    a.set_physical_metrics(Some(metric_8x16()));

    let report = adapt(&mut a, &mut c.node);
    assert!(
        matches!(report.boxes.as_slice(), [BoxRoute::Pixels { .. }]),
        "an under-ceiling body places as pixels — the fixture detects the ceiling specifically, \
         it does not refuse everything",
    );
    assert!(a.last_placement().is_some(), "a placement readback exists");
}

// -------------------------------------------------------------------------------------------------
// Bound-master selection: libgibson's exoneration control (the defect is upstream, in the consumer).
// -------------------------------------------------------------------------------------------------

#[test]
fn changed_master_at_same_key_re_selects_content_addressed() {
    let (a_src, b_src, _) = fine_pair(); // two distinct masters, same dimensions
    let mut a = TerminalGraphicsAdapter::new();
    a.set_physical_metrics(Some(PhysicalMetrics::from_window_size(
        (960, 576),
        (80, 48),
    )));

    // Frame 1: master A at key 1.
    let mut f1 = compile_box(&a_src, (40, 12), ImageKey(1), FitIntent::Contain);
    adapt(&mut a, &mut f1.node);
    let p1 = a.last_placement().expect("master A placed");
    a.commit();

    // Frame 2: a DIFFERENT master B at the SAME key.
    let mut f2 = compile_box(&b_src, (40, 12), ImageKey(1), FitIntent::Contain);
    adapt(&mut a, &mut f2.node);
    let p2 = a.last_placement().expect("master B placed");

    assert_ne!(
        p1.id, p2.id,
        "libgibson is content-addressed: a changed master re-selects a new id at the SAME key. \
         A stuck master is therefore the consumer binding its selection before the raster \
         (Minerva master_body() OnceLock / keyed_native), NOT a libgibson defect.",
    );
}

#[test]
fn over_ceiling_body_presents_as_pixels_via_bounded_or_downscaled_path() {
    let master = opaque(1024, 1280);
    let mut c = compile_box(&master, (64, 40), ImageKey(3), FitIntent::Contain);
    let mut a = TerminalGraphicsAdapter::new();
    a.set_physical_metrics(Some(metric_16x32()));

    let report = adapt(&mut a, &mut c.node);
    assert!(
        report.any_pixels(),
        "an over-ceiling keyed body must still present as pixels (bounded tiles or downscaled whole \
         image), not vanish to the cell fallback",
    );
    let placed: PlacedImage = a
        .last_placement()
        .expect("W1 places a bounded/downscaled image for the over-ceiling body");

    let uploaded_bytes = u64::from(placed.uploaded_px.0) * u64::from(placed.uploaded_px.1) * 4;
    assert!(
        uploaded_bytes <= CEILING as u64,
        "W1 keeps the actual upload within the 4 MiB ceiling (uploaded {:?})",
        placed.uploaded_px,
    );
    // Aspect preserved within ~1% of the 1024:1280 master (cross-multiply, integer).
    let (mw, mh) = (1024u64, 1280u64);
    let (uw, uh) = (placed.uploaded_px.0 as u64, placed.uploaded_px.1 as u64);
    assert!(
        uw * mh * 100 >= mw * uh * 99 && uw * mh * 100 <= mw * uh * 101,
        "W1 preserves the master aspect (uploaded {uw}×{uh} vs master {mw}×{mh})",
    );
}
