//! Kitty graphics wired through the whole renderer (`docs/design/v0.9-kitty-graphics-route.md`
//! sections 7, 9). Drives `Renderer -> TerminalTransaction -> bytes` on a headless session.
//!
//! V1: with `kitty_graphics = Supported` a pixel-image box emits its graphics APCs ahead of the
//! frame's cell bytes, and a resident unchanged box costs zero wire bytes next frame.
//! V2 (the regression lock): with `kitty_graphics = Unknown` the pixel-image render is
//! BYTE-IDENTICAL to a plain `ui::image` of the same flattened pixels — the fallback never
//! changes the existing cell path.

use gibson::raster::{flatten, RgbaRaster};
use gibson::ui::prelude::*;
use gibson::ui::UiRuntime;
use gibson::{Capability, Node, RenderMode, Renderer, TerminalSession};
use std::sync::Arc;
use std::time::Duration;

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

/// Lower one element inside an 80x24 column to a fresh `Node` (the renderer mutates the tree,
/// so every frame gets its own).
fn compile(el: Element<()>) -> Node {
    let tree = column::<()>().width(80).height(24).child(el);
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
    .node
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}
fn contains(hay: &[u8], needle: &[u8]) -> bool {
    find(hay, needle).is_some()
}

#[test]
fn v2_render_fallback_is_byte_identical_to_plain_image() {
    let source = sprite();

    let mut out_pixel = Vec::new();
    {
        let mut r = Renderer::new(RenderMode::Fullscreen);
        let mut s = TerminalSession::headless(80, 24); // caps: truecolor, kitty_graphics Unknown
        r.render(
            &mut compile(pixel_image(Arc::clone(&source), (40, 12))),
            &mut s,
            &mut out_pixel,
        )
        .unwrap();
    }

    // The exact cell path a plain image of the same black-flattened pixels produces — what
    // `pixel_image` lowers its fitted fallback from.
    let mut out_plain = Vec::new();
    {
        let flat = flatten(&source, (0, 0, 0));
        let mut r = Renderer::new(RenderMode::Fullscreen);
        let mut s = TerminalSession::headless(80, 24);
        r.render(
            &mut compile(image(&flat, (40, 12), "")),
            &mut s,
            &mut out_plain,
        )
        .unwrap();
    }

    assert!(!out_pixel.is_empty(), "the picture must actually draw");
    assert_eq!(
        out_pixel, out_plain,
        "kitty-Unknown fallback must be byte-identical to plain ui::image"
    );
    assert!(
        !contains(&out_pixel, b"\x1b_G"),
        "fallback must emit no kitty APC at all"
    );
}

#[test]
fn v1_render_emits_graphics_before_cells_then_steady_state_is_silent() {
    let source = sprite();
    let mut r = Renderer::new(RenderMode::Fullscreen);
    let mut s = TerminalSession::headless(80, 24);
    let mut caps = s.capabilities();
    caps.kitty_graphics = Capability::Supported;
    s.set_capabilities(caps);

    // Frame 1: upload + placement APCs, then the placeholder cell bytes.
    let mut out = Vec::new();
    r.render(
        &mut compile(pixel_image(Arc::clone(&source), (40, 12))),
        &mut s,
        &mut out,
    )
    .unwrap();

    let upload = find(&out, b"\x1b_Ga=t").expect("transmit (upload) APC");
    let place = find(&out, b"\x1b_Ga=p").expect("virtual placement APC");
    let glyph = find(&out, "\u{10EEEE}".as_bytes()).expect("placeholder glyph in the cell bytes");
    assert!(upload < place, "upload must precede placement");
    assert!(
        place < glyph,
        "all graphics APCs must precede the frame's cell bytes (same transaction, section 7)"
    );

    // Frame 2: identical content, same resident image — zero wire bytes, no re-upload.
    out.clear();
    let (_, _, bytes, _, _) = r
        .render(
            &mut compile(pixel_image(Arc::clone(&source), (40, 12))),
            &mut s,
            &mut out,
        )
        .unwrap();
    assert_eq!(
        bytes, 0,
        "a resident, unchanged pixel box costs zero wire bytes"
    );
    assert!(
        !contains(&out, b"\x1b_Ga=t"),
        "the steady frame must not re-upload"
    );
}
