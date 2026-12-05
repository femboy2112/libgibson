//! v0.9.0 RED slice: the source-preserving pixel image element
//! (`docs/design/v0.9-kitty-graphics-route.md`, section 12). Synthetic fixtures only.
//! `red_*` fail against the stubs and are GREEN's specification; `guard_*` pass today.
//!
//! The lowering seam now exists (GREEN): `pixel_image` carries its `Arc<RgbaRaster>`
//! onto the lowered `Node` as the inert `Node::pixel_source` field, so
//! `green_pixel_image_source_survives_compile` below asserts it survives `ui::frame`
//! with the same `Arc` and the fallback box size, next to the fitted cells.
use gibson::node::Node;
use gibson::raster::{RgbRaster, RgbaRaster};
use gibson::ui::prelude::*;
use std::sync::Arc;
use std::time::Duration;

/// First node in pre-order whose `pixel_source` is set.
fn find_pixel_source(node: &Node) -> Option<&Node> {
    if node.pixel_source.is_some() {
        return Some(node);
    }
    node.children.iter().find_map(find_pixel_source)
}

/// Whether any node in the tree carries a `pixel_source`.
fn any_pixel_source(node: &Node) -> bool {
    find_pixel_source(node).is_some()
}

/// 64x48 synthetic RGBA: opaque gradient, one fully transparent pixel, one
/// half-transparent pixel with a colour that differs from its neighbours.
fn sprite() -> Arc<RgbaRaster> {
    let (w, h) = (64u16, 48u16);
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.push([(x * 4) as u8, (y * 5) as u8, ((x + y) * 2) as u8, 255]);
        }
    }
    px[0] = [200, 10, 10, 0];
    px[5 * usize::from(w) + 7] = [10, 220, 30, 128];
    Arc::new(RgbaRaster::from_pixels(w, h, px).expect("valid synthetic raster"))
}

#[test]
fn red_pixel_image_keeps_the_same_source_arc() {
    let source = sprite();
    let element: Element<()> = pixel_image(Arc::clone(&source), (10, 3));
    let kept = element
        .image_source()
        .expect("pixel_image keeps its source");
    assert!(Arc::ptr_eq(&source, kept));
}

#[test]
fn red_pixel_image_source_keeps_alpha_and_full_resolution() {
    let source = sprite();
    // 10 x 3 cells = 10 x 6 half-cell pixels, far smaller than the 64 x 48 source.
    let element: Element<()> = pixel_image(Arc::clone(&source), (10, 3));
    let kept = element
        .image_source()
        .expect("pixel_image keeps its source");
    assert_eq!((kept.width(), kept.height()), (64, 48));
    assert_eq!(kept.pixels(), source.pixels());
    assert_eq!(kept.pixels()[0][3], 0);
    assert_eq!(kept.pixels()[5 * 64 + 7], [10, 220, 30, 128]);
}

#[test]
fn guard_existing_image_has_no_source() {
    let raster = RgbRaster::new(64, 48);
    let fitted: Element<()> = image(&raster, (10, 3), "alt");
    let area: Element<()> = image_area(&raster, (10, 3), "alt");
    assert!(fitted.image_source().is_none());
    assert!(area.image_source().is_none());
}

#[test]
fn green_pixel_image_source_survives_compile() {
    let source = sprite();
    // 40 x 12 cells: wide/tall enough to realize as the half-block image (>= 20 x 6),
    // so the lowering carries the source rather than leaving it an alt-text box.
    let tree = column::<()>()
        .width(80)
        .height(24)
        .child(pixel_image(Arc::clone(&source), (40, 12)));
    let mut ui: UiRuntime<()> = UiRuntime::new(skins::SWISS_SIGNAL);
    let compiled = ui
        .frame(
            &tree,
            UiEnvironment {
                width: 80,
                height: 24,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .expect("compile frame");
    let node = find_pixel_source(&compiled.node).expect("source survives lowering");
    let ps = node.pixel_source.as_ref().unwrap();
    // Same Arc (not a copy), full resolution and alpha preserved.
    assert!(Arc::ptr_eq(&source, &ps.raster));
    assert_eq!((ps.raster.width(), ps.raster.height()), (64, 48));
    assert_eq!(ps.raster.pixels()[0][3], 0);
    // The fallback box the cell path reserved (the pixel placement reuses it).
    assert_eq!((ps.cols, ps.rows), (40, 12));
}

#[test]
fn guard_plain_image_lowers_without_a_pixel_source() {
    let raster = RgbRaster::new(64, 48);
    let tree = column::<()>()
        .width(80)
        .height(24)
        .child(image(&raster, (40, 12), "alt"));
    let mut ui: UiRuntime<()> = UiRuntime::new(skins::SWISS_SIGNAL);
    let compiled = ui
        .frame(
            &tree,
            UiEnvironment {
                width: 80,
                height: 24,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .expect("compile frame");
    assert!(
        !any_pixel_source(&compiled.node),
        "an ordinary image must not carry a pixel source"
    );
}

#[test]
fn green_small_pixel_image_box_stays_alt_text_fallback_only() {
    // 10 x 3 cells is below the 20 x 6 image threshold: it realizes as alt text, so the
    // lowering must NOT attach a source (a tiny box is never silently turned to pixels).
    let source = sprite();
    let tree = column::<()>()
        .width(80)
        .height(24)
        .child(pixel_image(Arc::clone(&source), (10, 3)));
    let mut ui: UiRuntime<()> = UiRuntime::new(skins::SWISS_SIGNAL);
    let compiled = ui
        .frame(
            &tree,
            UiEnvironment {
                width: 80,
                height: 24,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .expect("compile frame");
    assert!(!any_pixel_source(&compiled.node));
}
