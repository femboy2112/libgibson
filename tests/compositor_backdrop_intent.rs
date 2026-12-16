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

use gibson::cell::{Cell, Color, Glyph, Line, Span, Style};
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

// ---------------------------------------------------------------------------
// DEFECT A — intent coverage reaches RichText spans and TextInput glyphs.
//
// `NodeKind::Text` already honours the intent (property 6/7). Its two siblings did
// not: `RichText` called `print_str_clipped(.., keep_bg = false)` unconditionally,
// and `paint_text_input` took no intent at all, painting ordinary opaque cells. A
// consumer (Minerva's composer is a `TextInput` marked `.over_backdrop()`) therefore
// still carried an opaque surface background on every typed glyph — the last Norton
// block on the view. These A/B tests are the consumer oracle: the inherited background
// must TRACK the underlay, not a fixed style fill.
// ---------------------------------------------------------------------------

/// An opaque underlay filled with a single background colour — the "stage" a marked
/// node must ride.
fn underlay_of(w: u16, h: u16, bg: Color) -> Surface {
    let mut s = Surface::new(w, h);
    for y in 0..h {
        for x in 0..w {
            s.set_cell(x, y, Cell::space(Style::new().bg(bg)));
        }
    }
    s
}

// (8) A `TextInput` marked `over_backdrop`: its visible TYPED glyphs and the BLANK space
//     between them ride the underlay beneath, not the opaque style background the skin
//     injects. Rendered A/B over two different underlays, the cell background must follow
//     the underlay — proof it rides the backdrop rather than a fixed fill.
//     RED before the fix: `paint_text_input` takes no `BackgroundIntent` and paints
//     `Cell::new(glyph, cell_style)` / `Cell::space(style)` — opaque cells carrying the
//     style's own background — so A and B show the SAME opaque block, never the underlay.
#[test]
fn text_input_typed_glyphs_and_space_over_backdrop_ride_the_underlay() {
    let (w, h) = (6u16, 1u16);
    // The input style deliberately carries an opaque (Norton) background.
    let ink_fg = Color::Rgb(230, 230, 230);
    let style = Style::new().fg(ink_fg).bg(Color::Rgb(40, 40, 40));

    // value "a b": a typed glyph, a blank space (an empty visible cell), a typed glyph.
    // Cursor parked at end-of-input (grapheme 3) so no painted cell carries the cursor
    // overlay — this isolates the plain typed-glyph background.
    let render = |bg: Color| -> Surface {
        let input = Node::text_input("a b", 3, None, style)
            .width(w as f32)
            .height(h as f32)
            .over_backdrop();
        let mut root = Node::stack()
            .width(w as f32)
            .height(h as f32)
            .child(Node::surface(Arc::new(underlay_of(w, h, bg))))
            .child(input);
        compute_layout(&mut root, w, h).unwrap();
        let mut surface = Surface::new(w, h);
        paint(&root, &mut surface);
        surface
    };

    let a_bg = Color::Rgb(18, 10, 28);
    let b_bg = Color::Rgb(8, 40, 24);
    let a = render(a_bg);
    let b = render(b_bg);

    for (sfc, bg, tag) in [(&a, a_bg, "A"), (&b, b_bg, "B")] {
        // cell 0 'a' (typed glyph), cell 1 ' ' (empty space), cell 2 'b' (typed glyph).
        for (x, g) in [(0u16, "a"), (1, " "), (2, "b")] {
            let cell = sfc.get(x, 0).unwrap();
            assert_eq!(cell.glyph.grapheme.as_str(), g, "{tag}: glyph at {x}");
            assert_eq!(
                cell.style.bg,
                Some(bg),
                "{tag}: typed input cell {x} ({g:?}) must ride the underlay, not the opaque style bg"
            );
            assert!(!cell.keep_bg, "{tag}: flag resolved at output for cell {x}");
        }
        // Foreground ink preserved across the flatten.
        assert_eq!(
            sfc.get(0, 0).unwrap().style.fg,
            Some(ink_fg),
            "{tag}: ink fg preserved"
        );
    }
    // The two renders differ ONLY in the inherited background — proof it tracks the backdrop.
    assert_ne!(
        a.get(0, 0).unwrap().style.bg,
        b.get(0, 0).unwrap().style.bg,
        "the typed-glyph background tracks the underlay, so A and B must differ"
    );
}

// (9) PRESERVE: a `TextInput` cursor's deliberate decoration survives `over_backdrop`. The
//     ordinary glyph rides the underlay; the glyph UNDER the cursor keeps its reverse-video
//     cursor overlay and is NOT silently flattened into the backdrop.
//     RED before the fix: the ordinary glyph does not ride the underlay at all (it keeps the
//     opaque style bg), so the first assertion fails on the pre-fix engine.
#[test]
fn text_input_cursor_decoration_survives_over_backdrop() {
    let (w, h) = (4u16, 1u16);
    let under = Color::Rgb(12, 30, 48);
    let style = Style::new()
        .fg(Color::Rgb(220, 220, 220))
        .bg(Color::Rgb(40, 40, 40));

    // Cursor on grapheme 0 ('a'); 'b' is an ordinary glyph. Default cursor_style = reverse.
    let input = Node::text_input("ab", 0, None, style)
        .width(w as f32)
        .height(h as f32)
        .over_backdrop();
    let mut root = Node::stack()
        .width(w as f32)
        .height(h as f32)
        .child(Node::surface(Arc::new(underlay_of(w, h, under))))
        .child(input);
    compute_layout(&mut root, w, h).unwrap();
    let mut surface = Surface::new(w, h);
    paint(&root, &mut surface);

    // The ordinary (non-cursor) glyph rides the backdrop.
    let b = surface.get(1, 0).unwrap();
    assert_eq!(b.glyph.grapheme.as_str(), "b");
    assert_eq!(
        b.style.bg,
        Some(under),
        "an ordinary input glyph rides the underlay"
    );
    assert!(!b.keep_bg);

    // The cursor glyph keeps its deliberate reverse-video decoration, not flattened away.
    let a = surface.get(0, 0).unwrap();
    assert_eq!(a.glyph.grapheme.as_str(), "a");
    assert!(
        a.style.reverse,
        "the glyph under the cursor keeps its deliberate reverse decoration"
    );
}

// (10) A `RichText` node marked `over_backdrop`: each styled span's glyphs ride the underlay,
//      not the opaque span backgrounds. A/B over two underlays. RED before the fix: the
//      `RichText` painter called `print_str_clipped(.., keep_bg = false)` unconditionally, so
//      each span kept its own opaque background (a Norton block) over the shimmer.
#[test]
fn rich_text_spans_over_backdrop_ride_the_underlay() {
    let (w, h) = (8u16, 1u16);
    let fg1 = Color::Rgb(240, 120, 10);
    let fg2 = Color::Rgb(10, 200, 240);
    // Spans deliberately carry opaque backgrounds.
    let line = Line::new()
        .span(Span::styled(
            "AB",
            Style::new().fg(fg1).bg(Color::Rgb(50, 0, 0)),
        ))
        .span(Span::styled(
            "CD",
            Style::new().fg(fg2).bg(Color::Rgb(0, 0, 50)),
        ));

    let render = |bg: Color| -> Surface {
        let rt = Node::line(line.clone())
            .width(w as f32)
            .height(h as f32)
            .over_backdrop();
        let mut root = Node::stack()
            .width(w as f32)
            .height(h as f32)
            .child(Node::surface(Arc::new(underlay_of(w, h, bg))))
            .child(rt);
        compute_layout(&mut root, w, h).unwrap();
        let mut surface = Surface::new(w, h);
        paint(&root, &mut surface);
        surface
    };

    let a_bg = Color::Rgb(22, 14, 30);
    let b_bg = Color::Rgb(6, 36, 20);
    let a = render(a_bg);
    let b = render(b_bg);

    for (sfc, bg, tag) in [(&a, a_bg, "A"), (&b, b_bg, "B")] {
        // 'A' is the first glyph of span 1; 'C' the first glyph of span 2.
        for (x, g, fg) in [(0u16, "A", fg1), (2, "C", fg2)] {
            let cell = sfc.get(x, 0).unwrap();
            assert_eq!(cell.glyph.grapheme.as_str(), g, "{tag}: span glyph at {x}");
            assert_eq!(
                cell.style.fg,
                Some(fg),
                "{tag}: span foreground preserved at {x}"
            );
            assert_eq!(
                cell.style.bg,
                Some(bg),
                "{tag}: span cell {x} must ride the underlay, not its opaque span bg"
            );
            assert!(!cell.keep_bg, "{tag}: flag resolved at output for cell {x}");
        }
    }
    assert_ne!(
        a.get(0, 0).unwrap().style.bg,
        b.get(0, 0).unwrap().style.bg,
        "the span background tracks the underlay, so A and B must differ"
    );
}

// (11) DEFECT B — nested inherited ink must resolve to the SAME backdrop as the flat
//      composition. Two `over_backdrop` glyphs stacked in one scratch cell, then composited
//      onto the stage, must land on the stage colour — exactly as if both had been composited
//      directly onto the stage. RED before the fix: the resolver treated the lower (still
//      unresolved) inherited glyph as an opaque boundary, so the upper glyph settled to
//      `Color::Reset` in the NESTED path while the FLAT path reached the stage.
#[test]
fn nested_inherited_ink_resolves_to_the_same_backdrop_as_flat() {
    let stage_bg = Color::Rgb(26, 10, 44); // the shimmer stage violet

    let mut ink_a = Surface::new_transparent(1, 1);
    ink_a.set_cell(0, 0, keep_bg_ink("A", Color::Rgb(9, 9, 9)));
    let mut ink_b = Surface::new_transparent(1, 1);
    ink_b.set_cell(0, 0, keep_bg_ink("B", Color::Rgb(7, 7, 7)));

    // NESTED: A then B composite within a transparent scratch layer, THEN onto the stage.
    let mut scratch = Surface::new_transparent(1, 1);
    scratch.blit_transparent_clipped(&ink_a, 0, 0, scratch.area());
    scratch.blit_transparent_clipped(&ink_b, 0, 0, scratch.area());
    // The upper glyph wins the cell but must STILL be riding the backdrop (flag intact),
    // because the lower inherited glyph it covered had not settled a background.
    assert_eq!(scratch.get(0, 0).unwrap().glyph.grapheme.as_str(), "B");
    assert!(
        scratch.get(0, 0).unwrap().keep_bg,
        "an inherited glyph over another unresolved inherited glyph must stay unresolved"
    );
    let mut nested = Surface::new(1, 1);
    nested.set_cell(0, 0, Cell::space(Style::new().bg(stage_bg)));
    nested.blit_transparent_clipped(&scratch, 0, 0, nested.area());

    // FLAT: A then B composite directly onto the stage.
    let mut flat = Surface::new(1, 1);
    flat.set_cell(0, 0, Cell::space(Style::new().bg(stage_bg)));
    flat.blit_transparent_clipped(&ink_a, 0, 0, flat.area());
    flat.blit_transparent_clipped(&ink_b, 0, 0, flat.area());

    let nested_cell = nested.get(0, 0).unwrap();
    let flat_cell = flat.get(0, 0).unwrap();
    assert_eq!(nested_cell.glyph.grapheme.as_str(), "B");
    assert_eq!(flat_cell.glyph.grapheme.as_str(), "B");
    assert_eq!(
        nested_cell.style.bg,
        Some(stage_bg),
        "nested inherited ink lands on the stage, not Color::Reset"
    );
    assert_eq!(
        nested_cell.style.bg, flat_cell.style.bg,
        "nested and flat inherited composition must resolve to the same backdrop"
    );
    assert!(
        !nested_cell.keep_bg && !flat_cell.keep_bg,
        "both resolve and consume the flag at the stage"
    );
}
