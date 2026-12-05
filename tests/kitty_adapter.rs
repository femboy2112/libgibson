//! Terminal graphics adapter: the per-frame, per-box kitty-vs-cell decision on a lowered
//! frame (`docs/design/v0.9-kitty-graphics-route.md` sections 9, 12, 15). Headless — no
//! terminal. V1 proves the pixel route emits the right APC byte stream and swaps the box to
//! placeholder cells; V2 proves every fallback route leaves the fitted cells untouched and
//! emits nothing (the byte-identical-fallback invariant at the adapter layer).

use gibson::graphics::adapter::{BoxRoute, TerminalGraphicsAdapter};
use gibson::graphics::frame::BoxFallback;
use gibson::graphics::kitty::{CacheLimits, FallbackReason, PLACEHOLDER};
use gibson::node::Node;
use gibson::raster::RgbaRaster;
use gibson::ui::prelude::*;
use gibson::ui::Compiled;
use gibson::{Capability, Color, ColorDepth, NodeKind, Surface};
use std::sync::Arc;
use std::time::Duration;

/// Deterministic 64x48 RGBA sprite with a transparent and a half-transparent pixel.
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

/// Lower a single 40x12-cell `pixel_image` of `source` to a `Compiled` frame.
fn compile_pixel_tree(source: &Arc<RgbaRaster>) -> Compiled<()> {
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

/// First raster surface in pre-order whose top-left cell is a kitty placeholder.
fn placeholder_surface(node: &Node) -> Option<&Surface> {
    if let NodeKind::Raster { surface } = &node.kind {
        if surface
            .get(0, 0)
            .and_then(|c| c.glyph.grapheme.chars().next())
            == Some(PLACEHOLDER)
        {
            return Some(surface);
        }
    }
    node.children.iter().find_map(placeholder_surface)
}

#[test]
fn v1_pixel_route_emits_apc_and_swaps_box_to_placeholder_cells() {
    let source = sprite();
    let mut compiled = compile_pixel_tree(&source);
    let mut adapter = TerminalGraphicsAdapter::new();

    let report = adapter.adapt(
        &mut compiled.node,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    let bytes = adapter.take_graphics();

    // Exactly one box, routed to pixels with a real (non-zero) id.
    assert_eq!(report.boxes.len(), 1);
    let id = match report.boxes[0] {
        BoxRoute::Pixels { id } => id,
        other => panic!("expected pixels, got {other:?}"),
    };
    assert_ne!(id, 0);
    assert!(report.any_pixels());

    // The graphics bytes carry a transmit (upload) then a virtual placement, in order.
    let t = bytes
        .windows(b"\x1b_Ga=t".len())
        .position(|w| w == b"\x1b_Ga=t")
        .expect("transmit APC present");
    let p = bytes
        .windows(b"\x1b_Ga=p".len())
        .position(|w| w == b"\x1b_Ga=p")
        .expect("placement APC present");
    assert!(t < p, "upload must precede placement");

    // The box's fitted cells were replaced by placeholder cells carrying the id in fg.
    let surface = placeholder_surface(&compiled.node).expect("placeholder raster in tree");
    let cell = surface.get(0, 0).expect("cell 0,0");
    assert_eq!(cell.glyph.grapheme.chars().next(), Some(PLACEHOLDER));
    assert_eq!(
        cell.style.fg,
        Some(Color::Rgb((id >> 16) as u8, (id >> 8) as u8, id as u8))
    );
}

/// Every fallback route must leave the fitted cells untouched and queue no graphics bytes.
fn assert_fallback(
    source: &Arc<RgbaRaster>,
    cap: Capability,
    depth: ColorDepth,
    get_env: impl Fn(&str) -> Option<String>,
    expected: FallbackReason,
) {
    let mut compiled = compile_pixel_tree(source);
    let mut adapter = TerminalGraphicsAdapter::new();
    let report = adapter.adapt(&mut compiled.node, cap, depth, false, get_env);
    let bytes = adapter.take_graphics();

    assert!(bytes.is_empty(), "fallback must emit no graphics bytes");
    assert_eq!(report.boxes, vec![BoxRoute::RouteFallback(expected)]);
    assert!(
        placeholder_surface(&compiled.node).is_none(),
        "fallback must not introduce placeholder cells"
    );
}

#[test]
fn v2_fallback_unknown_capability_keeps_cells() {
    assert_fallback(
        &sprite(),
        Capability::Unknown,
        ColorDepth::TrueColor,
        |_| None,
        FallbackReason::NotOptedIn,
    );
}

#[test]
fn v2_fallback_unsupported_capability_keeps_cells() {
    assert_fallback(
        &sprite(),
        Capability::Unsupported,
        ColorDepth::TrueColor,
        |_| None,
        FallbackReason::Unsupported,
    );
}

#[test]
fn v2_fallback_below_truecolor_keeps_cells() {
    assert_fallback(
        &sprite(),
        Capability::Supported,
        ColorDepth::Mono,
        |_| None,
        FallbackReason::NotTrueColor,
    );
}

#[test]
fn v2_fallback_under_multiplexer_keeps_cells() {
    assert_fallback(
        &sprite(),
        Capability::Supported,
        ColorDepth::TrueColor,
        |k: &str| (k == "TMUX").then(|| "/tmp/tmux-1000/default,1,0".to_string()),
        FallbackReason::Multiplexer,
    );
}

#[test]
fn steady_state_resident_box_emits_zero_bytes_on_the_second_frame() {
    let source = sprite();
    let mut adapter = TerminalGraphicsAdapter::new();

    // Frame 1: upload + placement, then confirm the write.
    let mut c1 = compile_pixel_tree(&source);
    adapter.adapt(
        &mut c1.node,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    let first = adapter.take_graphics();
    assert!(!first.is_empty(), "first frame uploads and places");
    adapter.commit();

    // Frame 2: identical content, same box — nothing to send (no re-upload thrash).
    let mut c2 = compile_pixel_tree(&source);
    adapter.adapt(
        &mut c2.node,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    let second = adapter.take_graphics();
    assert!(
        second.is_empty(),
        "a resident, unchanged box must emit zero graphics bytes, got {} bytes",
        second.len()
    );
    adapter.commit();
}

// ---------------------------------------------------------------------------------------------
// Per-frame upload budget on the LIVE adapter path — GAP 1 of the #475 Kitty audit. The adapter
// previously advertised CacheLimits::max_frame_bytes but never enforced it; it now budgets its
// frame plan from that limit. A `sprite` is 64x48 RGBA = 12288 raw bytes -> 16384 base64 payload.
// ---------------------------------------------------------------------------------------------

/// A distinct second sprite (one pixel changed), so it gets its own content id and its own
/// upload rather than coalescing with `sprite`.
fn sprite_distinct() -> Arc<RgbaRaster> {
    let base = sprite();
    let mut px: Vec<[u8; 4]> = base.pixels().to_vec();
    px[9] = [3, 5, 7, 255];
    Arc::new(RgbaRaster::from_pixels(64, 48, px).expect("valid synthetic raster"))
}

/// Lower a column of two distinct `pixel_image`s to a frame.
fn compile_two_pixel_tree(a: &Arc<RgbaRaster>, b: &Arc<RgbaRaster>) -> Compiled<()> {
    let tree = column::<()>()
        .width(80)
        .height(24)
        .child(pixel_image(Arc::clone(a), (40, 12)))
        .child(pixel_image(Arc::clone(b), (40, 12)));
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

#[allow(clippy::field_reassign_with_default)] // CacheLimits is #[non_exhaustive]
fn limits_with_frame_budget(max_frame_bytes: usize) -> CacheLimits {
    let mut limits = CacheLimits::default();
    limits.max_frame_bytes = max_frame_bytes;
    limits
}

/// With a per-frame upload budget of exactly one sprite's payload, the first pixel box uploads
/// and the second distinct box is deferred to the cell fallback this frame — proving the adapter
/// enforces CacheLimits::max_frame_bytes on the route it actually drives.
#[test]
fn frame_budget_defers_the_second_distinct_upload_on_the_live_route() {
    let a = sprite();
    let b = sprite_distinct();
    let mut compiled = compile_two_pixel_tree(&a, &b);
    let mut adapter = TerminalGraphicsAdapter::with_cache_limits(limits_with_frame_budget(16384));

    let report = adapter.adapt(
        &mut compiled.node,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );

    assert_eq!(report.boxes.len(), 2, "two pixel boxes");
    assert!(
        matches!(report.boxes[0], BoxRoute::Pixels { .. }),
        "first box uploads within budget, got {:?}",
        report.boxes[0]
    );
    assert_eq!(
        report.boxes[1],
        BoxRoute::PlanFallback(BoxFallback::FrameBudget),
        "the second distinct box is deferred over the frame budget",
    );

    // The deferred box kept the cell fallback: there is still a placeholder box (the first) in
    // the tree, and exactly one upload was queued.
    let bytes = adapter.take_graphics();
    let uploads = bytes
        .windows(b"\x1b_Ga=t".len())
        .filter(|w| *w == b"\x1b_Ga=t")
        .count();
    assert_eq!(uploads, 1, "only the admitted box uploaded");
}

#[allow(clippy::field_reassign_with_default)] // CacheLimits is #[non_exhaustive]
fn limits_with_salt(salt: u64) -> CacheLimits {
    let mut l = CacheLimits::default();
    l.salt = Some(salt);
    l
}

fn adapt_once_id(adapter: &mut TerminalGraphicsAdapter, src: &Arc<RgbaRaster>) -> u32 {
    let mut compiled = compile_pixel_tree(src);
    let report = adapter.adapt(
        &mut compiled.node,
        Capability::Supported,
        ColorDepth::TrueColor,
        false,
        |_| None,
    );
    match report.boxes[0] {
        BoxRoute::Pixels { id } => id,
        other => panic!("expected pixels, got {other:?}"),
    }
}

/// adapter.reset() (torn-write / screen-switch recovery) must rebuild the image cache with the
/// adapter's OWN limits, not defaults — otherwise a custom salt/cap is silently dropped. Observed
/// through the salt, which moves the content id.
#[test]
fn reset_preserves_custom_cache_limits() {
    let src = sprite();
    let id_default = adapt_once_id(&mut TerminalGraphicsAdapter::new(), &src);

    let mut adapter = TerminalGraphicsAdapter::with_cache_limits(limits_with_salt(0xBEEF));
    let id_salted = adapt_once_id(&mut adapter, &src);
    adapter.take_graphics();
    adapter.commit();
    assert_ne!(
        id_salted, id_default,
        "the salt moves the id away from the default"
    );

    adapter.reset();
    let id_after = adapt_once_id(&mut adapter, &src);
    assert_eq!(
        id_after, id_salted,
        "reset rebuilt the cache with the custom limits, not defaults"
    );
}
