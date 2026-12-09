//! RC17 Stage-to-Kitty lower-plane compositing witness (#146).

use gibson::graphics::adapter::TerminalGraphicsAdapter;
use gibson::graphics::kitty::kitty_transmit_rgba;
use gibson::graphics::metrics::PhysicalMetrics;
use gibson::raster::{Rgb, RgbRaster, RgbaRaster};
use gibson::stage::{
    FrameParts, PresentationDriver, PresentationOptions, RasterAnchor, RasterLimits, RasterPlane,
    StageFrame,
};
use gibson::ui::prelude::*;
use gibson::{Capability, ColorDepth, FitIntent, ImageKey};
use std::sync::Arc;
use std::time::Duration;

const VIEWPORT: (u16, u16) = (24, 10);
const CELLS: (u16, u16) = (20, 6);
const KEY: ImageKey = ImageKey(46);
const BACKDROP: Rgb = (7, 11, 53);
const LOWER_PLANE: Rgb = (226, 11, 139);
const FIGURE: Rgb = (12, 211, 29);

fn stage_frame(plane_offset: Option<i32>) -> StageFrame<()> {
    let mut source = RgbaRaster::new(4, 4);
    source.set(0, 0, [FIGURE.0, FIGURE.1, FIGURE.2, 255]);
    let body = pixel_image_keyed(Arc::new(source), CELLS, KEY, FitIntent::Contain)
        .show_through()
        .key("body");
    let tree = column::<()>()
        .width(VIEWPORT.0)
        .height(VIEWPORT.1)
        .gap(0)
        .padding(0)
        .child(spacer().height(1).grow(0.))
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
    let mut backdrop = RgbRaster::new(VIEWPORT.0, 2 * VIEWPORT.1);
    backdrop.pixels_mut().fill(BACKDROP);
    let mut planes = Vec::new();
    if let Some(offset_px) = plane_offset {
        let mut pane = RgbaRaster::new(CELLS.0, 2 * CELLS.1);
        pane.pixels_mut()
            .fill([LOWER_PLANE.0, LOWER_PLANE.1, LOWER_PLANE.2, 255]);
        planes.push(RasterPlane {
            anchor: RasterAnchor::Key(Key::named("body")),
            source: Arc::new(pane),
            offset_px: (offset_px, 0),
            z: 0,
        });
    }
    PresentationDriver::new(PresentationOptions::default())
        .unwrap()
        .resolve_frame(
            Duration::ZERO,
            FrameParts {
                compiled,
                viewport: VIEWPORT,
                underlay: &backdrop,
                planes: &planes,
                focus: None,
                demands: &[],
                omissions: &[],
                motion: MotionPreference::None,
            },
            RasterLimits {
                planes: 2,
                nodes: 256,
                pixels: 1 << 20,
            },
        )
        .unwrap()
}

fn adapter() -> TerminalGraphicsAdapter {
    // 2×2 physical pixels per cell. The Stage's 1×2 raster repeats horizontally when baked.
    let metrics = PhysicalMetrics::from_window_size((2 * VIEWPORT.0, 2 * VIEWPORT.1), VIEWPORT);
    let mut adapter = TerminalGraphicsAdapter::new();
    adapter.set_physical_metrics(Some(metrics));
    adapter
}

fn backdrop_at(stage: &StageFrame<()>, x: u16, y: u16) -> Rgb {
    let origin = stage.snapshot.keys[&Key::named("body")]
        .layout_rect
        .expect("the Stage resolved the keyed body");
    stage
        .snapshot
        .pixels
        .get(
            i32::from(origin.x + x),
            2 * i32::from(origin.y) + i32::from(y),
        )
        .unwrap()
}

fn assert_upload_matches_stage(adapter: &mut TerminalGraphicsAdapter, stage: &StageFrame<()>) {
    let mut root = stage.to_node();
    let report = adapter.adapt(
        &mut root,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    assert!(
        report.any_pixels(),
        "fixture must take the real pixel route"
    );
    let placement = adapter.placement(KEY).expect("keyed placement");
    let (width, height) = (2 * CELLS.0, 2 * CELLS.1);
    assert_eq!(placement.uploaded_px, (u32::from(width), u32::from(height)));

    // The square 4×4 source contain-fits to 12×12 at the box origin. Its opaque top-left
    // pixel covers a 3×3 square; all remaining pixels (including the right margin) show the
    // same already-resolved raster that the ordinary Stage paints as half-blocks.
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let (r, g, b) = if x < 3 && y < 3 {
                FIGURE
            } else {
                backdrop_at(stage, x / 2, y)
            };
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    let expected_upload =
        kitty_transmit_rgba(placement.id, u32::from(width), u32::from(height), &rgba);
    assert!(
        adapter.take_graphics().starts_with(&expected_upload),
        "wire upload must preserve the composed lower plane through transparent pixels and margins"
    );
    adapter.commit();
}

#[test]
fn raw_backdrop_still_matches_with_no_raster_planes() {
    let stage = stage_frame(None);
    assert_eq!(backdrop_at(&stage, 4, 4), BACKDROP);
    assert_upload_matches_stage(&mut adapter(), &stage);
}

#[test]
fn moved_lower_plane_appears_through_figure_and_margin() {
    let mut adapter = adapter();
    let left = stage_frame(Some(-3));
    assert_eq!(backdrop_at(&left, 4, 4), LOWER_PLANE);
    assert_eq!(backdrop_at(&left, 14, 4), LOWER_PLANE);
    assert_eq!(backdrop_at(&left, 19, 4), BACKDROP);
    assert_upload_matches_stage(&mut adapter, &left);

    let right = stage_frame(Some(6));
    assert_eq!(backdrop_at(&right, 4, 4), BACKDROP);
    assert_eq!(backdrop_at(&right, 14, 4), LOWER_PLANE);
    assert_eq!(backdrop_at(&right, 19, 4), LOWER_PLANE);
    assert_upload_matches_stage(&mut adapter, &right);
}
