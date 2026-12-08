//! DEATH-TO-NORTON L1 — generic background/ink compositing seam (seam #146 follow-on).
//!
//! The first red→green witness for the "composite over the backdrop instead of painting
//! an opaque cell background" capability. Four compositor properties, the no-residual-flag
//! guarantee, the authored raw-`Node` path, and the semantic (skin-driven) path that must
//! survive the skin's style overlay.
//!
//! Each `// RED before the fix:` note states how the test fails on the pre-seam engine, so
//! this file is a genuine red→green witness, not just a regression guard. The exhaustive
//! adapter/geometry matrix (wide-unicode, cursor, selection, spans, modal, ANSI
//! reconstruction oracle, per-tier goldens) is the separate full-capability round.

use gibson::cell::{Cell, Color, Glyph, Style};
use gibson::layout::compute_layout;
use gibson::node::Node;
use gibson::painter::paint;
use gibson::surface::Surface;
use std::sync::Arc;

fn keep_bg_ink(glyph: &str, fg: Color) -> Cell {
    let mut c = Cell::new(Glyph::new(glyph), Style::new().fg(fg));
    c.keep_bg = true;
    c
}

// (1) Inherit rides a transparent scratch layer and resolves against the deep background.
//     This is the behaviour the #146 avatar seam already relied on; it must not regress.
#[test]
fn inherit_rides_a_transparent_layer_to_the_deep_background() {
    let deep = Color::Rgb(10, 40, 80);

    let mut ink = Surface::new_transparent(1, 1);
    ink.set_cell(0, 0, keep_bg_ink("D", Color::Rgb(9, 9, 9)));

    // Over a transparent scratch layer the flag must survive (nothing to inherit yet).
    let mut scratch = Surface::new_transparent(1, 1);
    scratch.blit_transparent_clipped(&ink, 0, 0, scratch.area());
    assert!(
        scratch.get(0, 0).unwrap().keep_bg,
        "inherit must ride a transparent layer with the flag intact"
    );

    // Composited onto a real background it resolves and the flag is consumed.
    let mut deep_s = Surface::new(1, 1);
    deep_s.set_cell(0, 0, Cell::space(Style::new().bg(deep)));
    deep_s.blit_transparent_clipped(&scratch, 0, 0, deep_s.area());
    let cell = deep_s.get(0, 0).unwrap();
    assert_eq!(
        cell.style.bg,
        Some(deep),
        "resolves against the deep background"
    );
    assert!(!cell.keep_bg);
}

// (2) Inherit STOPS at an opaque terminal-default boundary; it does not ride into a
//     deeper layer. RED before the fix: the old resolver keyed off `bg.is_none()` alone,
//     so an opaque terminal-default cell (bg None) looked identical to a transparent
//     scratch — the flag stayed set and rode past the occluder onto the deeper colour.
#[test]
fn inherit_stops_at_an_opaque_terminal_default_boundary_not_a_deeper_layer() {
    let deep = Color::Rgb(90, 20, 20);

    let mut ink = Surface::new_transparent(1, 1);
    ink.set_cell(0, 0, keep_bg_ink("I", Color::Rgb(5, 5, 5)));

    // `Surface::new` cells are OPAQUE with a `None` background — an explicit
    // terminal-default occluder (the root surface floor).
    let mut occluder = Surface::new(1, 1);
    occluder.blit_transparent_clipped(&ink, 0, 0, occluder.area());
    let settled = occluder.get(0, 0).unwrap();
    assert_eq!(settled.glyph.grapheme.as_str(), "I");
    assert!(
        !settled.keep_bg,
        "the flag is consumed at the opaque terminal-default boundary"
    );
    assert_eq!(
        settled.style.bg,
        Some(Color::Reset),
        "an opaque terminal-default occluder resolves to Reset, not a deeper colour"
    );

    // Composited further onto a real background it must NOT borrow that colour.
    let mut deep_s = Surface::new(1, 1);
    deep_s.set_cell(0, 0, Cell::space(Style::new().bg(deep)));
    deep_s.blit_transparent_clipped(&occluder, 0, 0, deep_s.area());
    assert_eq!(
        deep_s.get(0, 0).unwrap().style.bg,
        Some(Color::Reset),
        "a resolved terminal-default must not ride onto a deeper layer"
    );
}

// (3) An inherited BLANK space still overwrites the glyph beneath it. This is WHY a no-fill
//     box must be NO PAINT rather than a rectangle of keep_bg spaces (property 4), and it
//     holds on both the old and new engines — a documented hazard, pinned.
#[test]
fn an_inherited_blank_space_overwrites_the_glyph_beneath() {
    let bg = Color::Rgb(30, 30, 30);
    let mut dst = Surface::new(1, 1);
    dst.set_cell(0, 0, Cell::new(Glyph::new("\u{2580}"), Style::new().bg(bg))); // ▀ half block

    let mut ink = Surface::new_transparent(1, 1);
    let mut blank = Cell::space(Style::new());
    blank.keep_bg = true;
    ink.set_cell(0, 0, blank);

    dst.blit_transparent_clipped(&ink, 0, 0, dst.area());
    let cell = dst.get(0, 0).unwrap();
    assert_eq!(
        cell.glyph.grapheme.as_str(),
        " ",
        "an inherited blank space replaces the glyph under it"
    );
    assert_eq!(
        cell.style.bg,
        Some(bg),
        "though it does inherit the background"
    );
}

// (4) A box marked over_backdrop is NO PAINT: it lays no background cells, so the half-block
//     glyph beneath survives — unlike a rectangle of inherited blanks (property 3), and
//     unlike an ordinary `.background(..)` fill. RED before the fix: a box with a background
//     colour always filled, overwriting the glyph beneath with opaque spaces.
#[test]
fn a_box_over_backdrop_is_no_paint_and_preserves_what_is_beneath() {
    let under_bg = Color::Rgb(12, 30, 12);
    let (w, h) = (3u16, 1u16);

    let mut underlay = Surface::new(w, h);
    for x in 0..w {
        underlay.set_cell(
            x,
            0,
            Cell::new(
                Glyph::new("\u{2580}"),
                Style::new().fg(Color::Rgb(1, 2, 3)).bg(under_bg),
            ),
        );
    }

    // Carries a background colour, but over_backdrop overrides it to NO PAINT.
    let boxed = Node::col()
        .width(w as f32)
        .height(h as f32)
        .background(Color::Rgb(200, 0, 0))
        .over_backdrop();

    let mut root = Node::stack()
        .width(w as f32)
        .height(h as f32)
        .child(Node::surface(Arc::new(underlay)))
        .child(boxed);
    compute_layout(&mut root, w, h).unwrap();
    let mut surface = Surface::new(w, h);
    paint(&root, &mut surface);

    let cell = surface.get(0, 0).unwrap();
    assert_eq!(
        cell.glyph.grapheme.as_str(),
        "\u{2580}",
        "a no-paint box leaves the half-block glyph beneath intact"
    );
    assert_eq!(
        cell.style.bg,
        Some(under_bg),
        "and the underlay background untouched"
    );
}

// (5) No residual inherit flag escapes compositing. A keep_bg cell that reaches the root
//     surface with nothing real beneath resolves to terminal default with the flag cleared.
//     RED before the fix: such a cell kept its flag and left bg None, silently escaping to
//     the renderer as a dangling inherit.
#[test]
fn no_residual_keep_bg_flag_escapes_after_compositing() {
    let (w, h) = (3u16, 1u16);

    let mut upper = Surface::new_transparent(w, h);
    upper.set_cell(1, 0, keep_bg_ink("K", Color::Rgb(7, 7, 7)));

    let mut root = Node::stack()
        .width(w as f32)
        .height(h as f32)
        .child(Node::raster(upper));
    compute_layout(&mut root, w, h).unwrap();
    let mut surface = Surface::new(w, h);
    paint(&root, &mut surface);

    for y in 0..h {
        for x in 0..w {
            assert!(
                !surface.get(x, y).unwrap().keep_bg,
                "no unresolved keep_bg flag may escape to output at ({x},{y})"
            );
        }
    }
    let k = surface.get(1, 0).unwrap();
    assert_eq!(k.glyph.grapheme.as_str(), "K");
    assert_eq!(
        k.style.bg,
        Some(Color::Reset),
        "ink with nothing real beneath resolves to terminal default"
    );
}

// (6) Authored (raw Node): text marked over_backdrop rides the underlay beneath it instead
//     of carrying its own opaque style background. RED before the fix: the text kept its
//     opaque style bg (a Norton block) over the shimmer.
#[test]
fn authored_text_over_backdrop_rides_the_underlay() {
    let shimmer = Color::Rgb(18, 10, 28);
    let (w, h) = (6u16, 1u16);

    let mut underlay = Surface::new(w, h);
    for x in 0..w {
        underlay.set_cell(x, 0, Cell::space(Style::new().bg(shimmer)));
    }

    // The text style deliberately carries an opaque bg; over_backdrop must drop it.
    let text = Node::text(
        "Hi",
        Style::new()
            .fg(Color::Rgb(230, 230, 230))
            .bg(Color::Rgb(40, 40, 40)),
    )
    .over_backdrop();

    let mut root = Node::stack()
        .width(w as f32)
        .height(h as f32)
        .child(Node::surface(Arc::new(underlay)))
        .child(text);
    compute_layout(&mut root, w, h).unwrap();
    let mut surface = Surface::new(w, h);
    paint(&root, &mut surface);

    let cell = surface.get(0, 0).unwrap();
    assert_eq!(cell.glyph.grapheme.as_str(), "H", "ink glyph placed");
    assert_eq!(
        cell.style.fg,
        Some(Color::Rgb(230, 230, 230)),
        "ink foreground preserved"
    );
    assert_eq!(
        cell.style.bg,
        Some(shimmer),
        "text rides the underlay, not its own opaque background"
    );
    assert!(!cell.keep_bg, "flag resolved by output");
}

// (7) Authored (semantic, skin-driven): a label marked over_backdrop inherits the layer
//     beneath it (the screen's own background fill) rather than the opaque skin surface the
//     resolved style injects. This is the correction-#1 case: the intent must survive the
//     skin style overlay, and it is applied at paint time on BOTH compile paths.
//     RED before the fix: `Skin::resolve` injects the surface colour into every text style,
//     so the label painted an opaque surface block regardless of authoring.
#[test]
fn semantic_label_over_backdrop_inherits_the_backdrop_not_the_skin_surface() {
    use gibson::ui::prelude::*;
    use std::time::Duration;

    fn view(backdrop: bool) -> Element<&'static str> {
        let lbl = label("RIDE");
        let lbl = if backdrop { lbl.over_backdrop() } else { lbl };
        screen().key("s").child(lbl)
    }

    let (w, h) = (24u16, 6u16);
    let env = UiEnvironment {
        width: w,
        height: h,
        color_depth: gibson::ColorDepth::TrueColor,
        motion: MotionPreference::None,
        ..UiEnvironment::default()
    };

    let render = |backdrop: bool| {
        let compiled = UiRuntime::new(skins::BLACK_ICE)
            .frame(&view(backdrop), env, Duration::ZERO)
            .unwrap();
        let mut node = compiled.node;
        compute_layout(&mut node, w, h).unwrap();
        let mut surface = Surface::new(w, h);
        paint(&node, &mut surface);
        surface
    };

    // Find the label's first glyph ('R') at its laid-out position.
    fn find_glyph(s: &Surface, g: &str) -> (u16, u16) {
        for y in 0..s.height {
            for x in 0..s.width {
                if s.get(x, y).unwrap().glyph.grapheme.as_str() == g {
                    return (x, y);
                }
            }
        }
        panic!("glyph {g:?} not found in render");
    }

    // The screen's own background fill: the first blank cell carrying a background
    // (everything the label text does not cover), located wherever layout puts it.
    fn screen_fill_bg(s: &Surface) -> Option<Color> {
        for y in 0..s.height {
            for x in 0..s.width {
                let c = s.get(x, y).unwrap();
                if c.glyph.grapheme.as_str() == " " && c.style.bg.is_some() {
                    return c.style.bg;
                }
            }
        }
        None
    }

    let plain = render(false);
    let backdrop = render(true);

    let fill_bg = screen_fill_bg(&plain);
    assert!(fill_bg.is_some(), "the screen paints a background fill");

    let (rx, ry) = find_glyph(&plain, "R");
    let plain_r = plain.get(rx, ry).unwrap();
    let backdrop_r = backdrop.get(rx, ry).unwrap();
    assert_eq!(
        backdrop_r.glyph.grapheme.as_str(),
        "R",
        "label glyph still placed"
    );

    // Without over_backdrop the label carries an opaque surface block distinct from the fill.
    assert_ne!(
        plain_r.style.bg, fill_bg,
        "a plain label paints its own opaque surface background (the Norton block)"
    );
    // With over_backdrop it rides the screen's background fill beneath it, flag consumed.
    assert_eq!(
        backdrop_r.style.bg, fill_bg,
        "an over_backdrop label inherits the backdrop beneath it"
    );
    assert!(!backdrop_r.keep_bg, "resolved by output");
}
