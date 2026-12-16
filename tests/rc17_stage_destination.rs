//! Physical destination and cell observations from the same Stage frame. Wire bytes are plans.

use gibson::graphics::adapter::{BoxRoute, TerminalGraphicsAdapter, UploadDisposition};
use gibson::graphics::frame::BoxFallback;
use gibson::graphics::kitty::{CacheLimits, FallbackReason};
use gibson::graphics::metrics::PhysicalMetrics;
use gibson::raster::{RgbRaster, RgbaRaster};
use gibson::stage::{
    FrameParts, PresentationDriver, PresentationOptions, RasterAnchor, RasterLimits, RasterPlane,
    StageFrame,
};
use gibson::ui::prelude::*;
use gibson::{Capability, ColorDepth, FitIntent, ImageKey};
use std::sync::Arc;
use std::time::Duration;

const KEY: ImageKey = ImageKey(17);

fn compose(
    viewport: (u16, u16),
    cells: (u16, u16),
    source: &RgbRaster,
    master: Arc<RgbaRaster>,
    planes: &[RasterPlane],
    fit: FitIntent,
) -> StageFrame<()> {
    let tree = column::<()>().width(viewport.0).height(viewport.1).child(
        pixel_image_keyed(master, cells, KEY, fit)
            .show_through()
            .key("sample"),
    );
    let mut ui = UiRuntime::new(skins::SWISS_SIGNAL);
    let compiled = ui
        .frame(
            &tree,
            UiEnvironment {
                width: viewport.0,
                height: viewport.1,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .unwrap();
    PresentationDriver::new(PresentationOptions::default())
        .unwrap()
        .resolve_frame_from_source(
            Duration::ZERO,
            FrameParts {
                compiled,
                viewport,
                underlay: source,
                planes,
                focus: None,
                demands: &[],
                omissions: &[],
                motion: MotionPreference::None,
            },
            RasterLimits {
                planes: 4,
                nodes: 32,
                pixels: 1 << 22,
            },
        )
        .unwrap()
}

fn metrics(viewport: (u16, u16), cell_px: (u16, u16)) -> PhysicalMetrics {
    PhysicalMetrics::from_window_size((viewport.0 * cell_px.0, viewport.1 * cell_px.1), viewport)
}

/// Decode the actual kitty transmit chain independently of its raster encoder and metadata.
fn upload_bytes(wire: &[u8]) -> Vec<u8> {
    fn value(c: u8) -> u8 {
        match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => 0,
            _ => panic!("invalid payload character"),
        }
    }
    let mut image = Vec::new();
    for record in std::str::from_utf8(wire).unwrap().split("\x1b\\") {
        let Some((header, data)) = record.split_once(';') else {
            continue;
        };
        if !header.starts_with("\x1b_Ga=t,") && !header.starts_with("\x1b_Gq=2,m=") {
            continue;
        }
        for group in data.as_bytes().chunks_exact(4) {
            let (a, b, c, d) = (
                value(group[0]),
                value(group[1]),
                value(group[2]),
                value(group[3]),
            );
            image.push(a << 2 | b >> 4);
            if group[2] != b'=' {
                image.push(b << 4 | c >> 2);
            }
            if group[3] != b'=' {
                image.push(c << 6 | d);
            }
        }
    }
    image
}

#[test]
fn large_stage_sample_preserves_native_route_clip_geometry_and_fit_at_the_raw_ceiling() {
    let viewport = (70, 54);
    let cells = (48, 40);
    let mut backdrop = RgbRaster::new(viewport.0, 2 * viewport.1);
    backdrop.clear((33, 24, 55));
    let mut master = RgbaRaster::new(384, 672);
    for y in 0..672 {
        for x in 192..384 {
            master.set(x, y, [221, 130, 22, 255]);
        }
    }
    let frame = compose(
        viewport,
        cells,
        &backdrop,
        Arc::new(master),
        &[],
        FitIntent::Cover,
    );
    let mut adapter = TerminalGraphicsAdapter::new();
    adapter.set_physical_metrics(Some(metrics(viewport, (18, 36))));
    adapter.set_telemetry_enabled(true);
    let r = adapter.adapt(
        &mut frame.to_node(),
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    assert!(
        r.any_pixels(),
        "the actual Stage path fits a reduced pixel upload: {r:?}"
    );
    let p = adapter.placement(KEY).expect("keyed native report");
    assert_eq!(
        adapter.image_route(KEY),
        Some(BoxRoute::Pixels { id: p.id })
    );
    assert_eq!(p.sampled_px, (864, 1440));
    assert_eq!(p.source_px, (384, 672));
    assert_eq!(p.cell_box, cells);
    assert_eq!(
        (
            p.visible_cells.unwrap().width,
            p.visible_cells.unwrap().height
        ),
        cells
    );
    assert_eq!(p.fit, FitIntent::Cover);
    assert_eq!(p.realized_fit, FitIntent::Contain);
    assert!(p.budget_limited);
    assert_eq!(p.upload, UploadDisposition::Queued);
    let (uw, uh) = p.uploaded_px;
    let actual = usize::try_from(uw * uh * 4).unwrap();
    assert!(actual <= CacheLimits::default().max_upload_bytes);
    assert_eq!(
        adapter.telemetry().unwrap().upload_payload_bytes,
        actual.div_ceil(3) * 4
    );
    let rgba = upload_bytes(&adapter.take_graphics());
    assert_eq!(rgba.len(), actual);
    assert_eq!(
        &rgba[..4],
        &[33, 24, 55, 255],
        "transparent figure edge samples Stage"
    );
    let mut origin = (p.content_px.width as usize - 1) * 4;
    assert_eq!(
        &rgba[origin..origin + 4],
        &[221, 130, 22, 255],
        "opaque source survives"
    );
    origin = (uw as usize - 1) * 4;
    assert_eq!(
        &rgba[origin..origin + 4],
        &[33, 24, 55, 255],
        "contain margin samples Stage"
    );
    adapter.commit();
    adapter.adapt(
        &mut frame.to_node(),
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    assert_eq!(
        adapter.placement(KEY).unwrap().upload,
        UploadDisposition::Reused
    );
    assert!(
        adapter.take_graphics().is_empty(),
        "identical rich frame has no extra upload"
    );

    adapter.set_physical_metrics(None);
    adapter.adapt(
        &mut frame.to_node(),
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    assert_eq!(
        adapter.image_route(KEY),
        Some(BoxRoute::PlanFallback(BoxFallback::NoMetrics))
    );
    assert!(adapter.placement(KEY).is_none());
    adapter.adapt(
        &mut frame.to_node(),
        Capability::Unsupported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    assert_eq!(
        adapter.image_route(KEY),
        Some(BoxRoute::RouteFallback(FallbackReason::Unsupported))
    );
}

fn dense_frame(flip: bool, lower_offset: i32, pre_sampled: bool) -> StageFrame<()> {
    // The existing UI lowering reserves native candidates at 20x6 cells and up.
    // Give this sampling witness a valid 24x8 box and an exactly 8x16 density.
    let mut source = if pre_sampled {
        RgbRaster::new(24, 16)
    } else {
        RgbRaster::new(192, 128)
    };
    for y in 0..i32::from(source.height()) {
        for x in 0..i32::from(source.width()) {
            // The old half-block branch averages eight source columns: (20 + 200)/2.
            let red = if pre_sampled {
                110
            } else if (x % 2 == 0) == flip {
                20
            } else {
                200
            };
            source.set(x, y, (red, 60, 90));
        }
    }
    let mut layer = RgbaRaster::new(2, 2);
    layer.pixels_mut().fill([9, 211, 17, 255]);
    compose(
        (24, 8),
        (24, 8),
        &source,
        Arc::new(RgbaRaster::new(16, 16)),
        &[RasterPlane {
            anchor: RasterAnchor::Key(Key::named("sample")),
            source: Arc::new(layer),
            offset_px: (lower_offset, 2),
            z: 1,
        }],
        FitIntent::Contain,
    )
}

fn dense_payload(frame: &StageFrame<()>) -> Vec<u8> {
    let mut a = TerminalGraphicsAdapter::new();
    a.set_physical_metrics(Some(metrics((24, 8), (8, 16))));
    let route = a.adapt(
        &mut frame.to_node(),
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    assert!(
        route.any_pixels(),
        "dense witness takes the native route: {route:?}"
    );
    let rgba = upload_bytes(&a.take_graphics());
    assert_eq!(rgba.len(), 192 * 128 * 4);
    rgba
}

#[test]
fn source_detail_can_disagree_in_native_while_cells_agree_and_planes_still_move() {
    let a = dense_frame(false, 1, false);
    let b = dense_frame(true, 1, false);
    let moved = dense_frame(false, 2, false);
    assert_eq!(
        a.snapshot.pixels, b.snapshot.pixels,
        "legacy pre-sample would erase the fine pair"
    );
    assert_eq!(a.snapshot.cells, b.snapshot.cells);
    assert_ne!(
        a.snapshot.pixels, moved.snapshot.pixels,
        "coarse moving control survives cells"
    );
    let (a, b, moved) = (dense_payload(&a), dense_payload(&b), dense_payload(&moved));
    assert_eq!(&a[..4], &[200, 60, 90, 255]);
    assert_eq!(&b[..4], &[20, 60, 90, 255]);
    let at = (16 * 192 + 8) * 4;
    assert_eq!(
        &a[at..at + 4],
        &[9, 211, 17, 255],
        "lower plane layers across transparent air"
    );
    assert_eq!(
        &moved[at..at + 4],
        &[200, 60, 90, 255],
        "lower plane moves with its resolved clip"
    );

    // Negative control: the original cell-first pipeline uploads the same number of
    // pixels as the native route but cannot distinguish this pair. The assertion above
    // therefore measures retained information independent of the dimensions on the wire.
    let pre_a = dense_payload(&dense_frame(false, 1, true));
    let pre_b = dense_payload(&dense_frame(true, 1, true));
    assert_eq!(pre_a.len(), a.len());
    assert_eq!(pre_a, pre_b);
    assert_eq!(&pre_a[..4], &[110, 60, 90, 255]);
}
