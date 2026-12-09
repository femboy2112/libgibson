//! RC17 cache-before-bake witness for the real Stage and Kitty adapter (#143, #146).

use gibson::graphics::adapter::{FrameTelemetry, TerminalGraphicsAdapter};
use gibson::graphics::metrics::PhysicalMetrics;
use gibson::node::Node;
use gibson::raster::{RgbRaster, RgbaRaster};
use gibson::stage::{FrameParts, PresentationDriver, PresentationOptions, RasterLimits};
use gibson::ui::prelude::*;
use gibson::{Capability, ColorDepth, FitIntent, ImageKey};
use std::sync::Arc;
use std::time::Duration;

const KEY: ImageKey = ImageKey(172);
const VIEWPORT: (u16, u16) = (24, 10);
const BODY_CELLS: (u16, u16) = (20, 6);

fn frame(underlay_blue: u8, foreground_red: u8, top_padding: u16) -> Node {
    let mut master = RgbaRaster::new(4, 4);
    master.pixels_mut()[0] = [foreground_red, 13, 17, 255];
    let body = pixel_image_keyed(Arc::new(master), BODY_CELLS, KEY, FitIntent::Contain)
        .show_through()
        .key("body");
    let tree = column::<()>()
        .width(VIEWPORT.0)
        .height(VIEWPORT.1)
        .gap(0)
        .padding(0)
        .child(spacer().height(top_padding).grow(0.))
        .child(body);
    let mut ui = UiRuntime::new(skins::SWISS_SIGNAL);
    let compiled = ui
        .frame(
            &tree,
            UiEnvironment {
                width: VIEWPORT.0,
                height: VIEWPORT.1,
                motion: MotionPreference::None,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .unwrap();
    let mut underlay = RgbRaster::new(VIEWPORT.0, 2 * VIEWPORT.1);
    for y in 0..2 * i32::from(VIEWPORT.1) {
        for x in 0..i32::from(VIEWPORT.0) {
            underlay.set(x, y, (x as u8, y as u8, underlay_blue));
        }
    }
    PresentationDriver::new(PresentationOptions::default())
        .unwrap()
        .resolve_frame(
            Duration::ZERO,
            FrameParts {
                compiled,
                viewport: VIEWPORT,
                underlay: &underlay,
                planes: &[],
                focus: None,
                demands: &[],
                omissions: &[],
                motion: MotionPreference::None,
            },
            RasterLimits {
                planes: 4,
                nodes: 256,
                pixels: 1 << 20,
            },
        )
        .unwrap()
        .to_node()
}

fn set_cell_size(adapter: &mut TerminalGraphicsAdapter, cell: (u16, u16)) {
    adapter.set_physical_metrics(Some(PhysicalMetrics::from_window_size(
        (VIEWPORT.0 * cell.0, VIEWPORT.1 * cell.1),
        VIEWPORT,
    )));
}

fn adapter() -> TerminalGraphicsAdapter {
    let mut adapter = TerminalGraphicsAdapter::new();
    assert!(adapter.telemetry().is_none());
    adapter.set_telemetry_enabled(true);
    set_cell_size(&mut adapter, (8, 16));
    adapter
}

fn plan(adapter: &mut TerminalGraphicsAdapter, mut node: Node) -> (u32, FrameTelemetry, Vec<u8>) {
    let report = adapter.adapt(
        &mut node,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    assert!(
        report.any_pixels(),
        "fixture must enter the pixel route: {report:?}"
    );
    let placement = adapter.placement(KEY).expect("keyed body has a placement");
    assert_eq!(
        placement.cell_box, BODY_CELLS,
        "fixture uses the full reserved box"
    );
    (
        placement.id,
        adapter.telemetry().unwrap(),
        adapter.take_graphics(),
    )
}

fn assert_fresh(telemetry: FrameTelemetry, wire: &[u8]) {
    assert_eq!(telemetry.bake_calls, 1, "the new frame bakes once");
    assert!(
        telemetry.bytes_hashed > 0,
        "the new raster entered content hashing"
    );
    assert_eq!(telemetry.uploads, 1);
    let upload_apc = b"\x1b_Ga=t";
    assert!(wire
        .windows(upload_apc.len())
        .any(|chunk| chunk == upload_apc));
}

#[test]
fn an_identical_frame_avoids_baking_hashing_and_uploading() {
    let mut adapter = adapter();
    let (first_id, cold, wire) = plan(&mut adapter, frame(51, 71, 1));
    assert_fresh(cold, &wire);
    adapter.commit();

    // Resolve a fresh Stage node and fresh source allocations with byte-identical inputs.
    let (second_id, warm, wire) = plan(&mut adapter, frame(51, 71, 1));
    assert_eq!(second_id, first_id);
    assert_eq!(warm.uploads, 0);
    assert!(wire.is_empty(), "a resident box needs no graphics commands");
    assert_eq!(
        warm.bake_calls, 0,
        "residency must bypass the full-box bake"
    );
    assert_eq!(
        warm.bytes_hashed, 0,
        "the resident bake must bypass hashing too"
    );
}

#[test]
fn changed_master_underlay_origin_and_cell_size_each_rebuild() {
    let mut adapter = adapter();
    let (mut previous, cold, wire) = plan(&mut adapter, frame(51, 71, 1));
    assert_fresh(cold, &wire);
    adapter.commit();

    for (blue, red, padding, cell) in [
        (53, 71, 1, (8, 16)),
        (53, 83, 1, (8, 16)),
        (53, 83, 2, (8, 16)),
        (53, 83, 2, (9, 18)),
    ] {
        set_cell_size(&mut adapter, cell);
        let (id, telemetry, wire) = plan(&mut adapter, frame(blue, red, padding));
        assert_fresh(telemetry, &wire);
        assert_ne!(
            id, previous,
            "a changed image must not replay the earlier resident id"
        );
        previous = id;
        adapter.commit();
    }
}

#[test]
fn abandoned_frame_and_reset_require_a_fresh_upload() {
    let mut adapter = adapter();
    let (first_id, cold, wire) = plan(&mut adapter, frame(51, 71, 1));
    assert_fresh(cold, &wire);

    // The adapter planned those bytes but the write was never confirmed.
    let (retry_id, retry, wire) = plan(&mut adapter, frame(51, 71, 1));
    assert_fresh(retry, &wire);
    assert_eq!(
        retry_id, first_id,
        "same content still resolves deterministically"
    );
    adapter.commit();

    adapter.reset();
    let (_, after_reset, wire) = plan(&mut adapter, frame(51, 71, 1));
    assert_fresh(after_reset, &wire);
}
