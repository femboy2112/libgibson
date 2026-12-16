//! RC17 W1 — DEATH-TO-NORTON, the BLADE / INFO-PANE render path (seam #146 follow-on).
//!
//! Extends the `compositor_backdrop_intent` oracle (which proved the generic
//! `BackgroundIntent::Inherit` / `keep_bg` show-through for the MAIN Context compositor's
//! Text / RichText / TextInput, landed in rc.16 at d249f17 — composer / nameplate /
//! empty-state) to the DIFFERENT path the blade / info panes take.
//!
//! The blade Norton block is NOT a box fill and NOT the main compositor. It is the
//! skin-baked per-cell TEXT-STYLE background (`styles.*.bg(surface)`, skin.rs:255, applied
//! under every chrome including `Chrome::Rail`, which the Minerva skin uses globally). It
//! reaches the stage through a TWO-LEG topology verified in libgibson source at 09a2e11:
//!
//!   (a) a grammar is compiled and painted into a STANDALONE `Surface` (`Surface::new`, an
//!       opaque `Cell::default` floor), then
//!   (b) that surface is composited over the parent/stage via a `raster()` node
//!       (`NodeKind::Raster` -> `Surface::blit_transparent_clipped`, painter.rs).
//!
//! Leg (b) ALREADY honours show-through: the blit runs a `keep_bg` source cell through
//! `resolve_keep_bg_over_dst`, inheriting the stage beneath — IF the cell still carries the
//! flag. Two gaps closed by this lane's fix:
//!
//!   * leg (a): painting an `Inherit` cell into the opaque `Surface::new` floor resolved the
//!     inherit against that floor immediately (`bg=None` floor -> `Color::Reset`, flag
//!     consumed) BEFORE the raster blit, so the glyph landed opaque over the stage. The fix
//!     is `gibson::paint_over_backdrop`, a standalone-paint mode that keeps the flag over a
//!     bare opaque floor so it rides the blit and resolves against the real stage.
//!   * leg (b-source): the per-cell Norton background lives on grammar-INTERIOR text cells a
//!     consumer cannot reach with `Element::over_backdrop` (lowering marks only the OUTER
//!     node). The fix is `Node::over_backdrop_text`, which marks every interior
//!     Text/RichText/TextInput node `Inherit` while leaving boxes/borders/rasters `Paint`.
//!
//! Default = `Paint` stays byte-identical: ordinary `paint()` is untouched, and a node never
//! passed through the new APIs renders exactly as before — so deliberate chrome (a grammar's
//! status / header / footer, built separately and not transformed) stays opaque, the
//! keep-control here. #369 blade goldens are unchanged.
//!
//! W2 (seam #146 follow-on) — the LIVING pane. The Human-Chat / installed-stage pane does NOT
//! take the standalone-surface + raster topology above. It renders a typed `Element` TREE
//! composited by the MAIN Context compositor (the Inherit-aware one from d249f17): no standalone
//! `Surface`, no `raster()`. So the NODE-level APIs (`paint_over_backdrop` / `Node::over_backdrop_text`),
//! applied post-compile inside `paint()`, never run on this path — they are inert there. And the
//! only ELEMENT-level control, `Element::over_backdrop`, lowers to the OUTER node alone
//! (compile.rs marks `node.over_backdrop()`), so it cannot reach the skin-baked per-cell Norton
//! background on grammar-INTERIOR text. The W2 fix is `Element::over_backdrop_text`, the element
//! analog of `Node::over_backdrop_text`: during lowering it marks every interior text node
//! `Inherit`, so the main compositor rides the stage with no raster/floor-deferral needed (that
//! was the standalone-surface problem, which the Living path does not have). Same keep-controls:
//! boxes / status / header / footer stay `Paint`. The W2 gap-control proves `Element::over_backdrop`
//! is insufficient for interior text; the W2 guard proves `Element::over_backdrop_text` closes it.
//!
//! Discipline: authored RED-first (compiles-and-fails against real types) before the W1 src;
//! both end-to-end cases went green when the two legs landed, so they now run by DEFAULT as
//! regression guards — DEATH-TO-NORTON regressed once (that is why W1 exists), and an
//! `#[ignore]`d witness guards nothing in CI. The GREEN controls calibrate the probe per #143:
//! the positive control proves the capability + harness are real (the element rides the
//! backdrop in the main path), the keep-control proves the probe detects an opaque block
//! (Default = Paint stays opaque through the blade path), and the node-transform control
//! proves `over_backdrop_text` touches only text — the probe is neither trivially green nor
//! red. The RED→GREEN transition is preserved as a checkpoint in the W1 commit history.

use gibson::cell::{Cell, Color, Style};
use gibson::layout::compute_layout;
use gibson::node::{BackgroundIntent, Node, NodeKind};
use gibson::painter::{paint, paint_over_backdrop};
use gibson::surface::Surface;
use gibson::ui::prelude::*;
use gibson::ColorDepth;
use std::sync::Arc;

type Msg = ();

const EW: u16 = 40;
const EH: u16 = 6;

// Two distinct stages. A blade cell that truly rides the backdrop must TRACK whichever one
// is beneath it (A != B) — the adapter-robust oracle, independent of the exact skin colour.
const STAGE_A: Color = Color::Rgb(18, 10, 28); // deep violet
const STAGE_B: Color = Color::Rgb(6, 40, 22); // deep green

// The Minerva skin is `Chrome::Rail` globally; BLACK_ICE is the libgibson Rail skin and
// bakes `surface` into its text styles exactly the same way (skin.rs:255), so it reproduces
// the per-cell Norton background without reaching into Minerva's own skin table.
fn rail_skin() -> Skin {
    skins::BLACK_ICE
}

fn env(depth: ColorDepth) -> UiEnvironment {
    UiEnvironment {
        width: EW,
        height: EH,
        color_depth: depth,
        ..UiEnvironment::default()
    }
}

/// An opaque single-colour underlay — the "stage" a blade cell must ride.
fn stage(bg: Color) -> Surface {
    let mut s = Surface::new(EW, EH);
    for y in 0..EH {
        for x in 0..EW {
            s.set_cell(x, y, Cell::space(Style::new().bg(bg)));
        }
    }
    s
}

/// Compile one element through the real skin and lay it out at the panel size.
fn lower(skin: Skin, depth: ColorDepth, el: Element<Msg>) -> Node {
    let cx = BuildCx::new(skin, env(depth));
    let mut node = compile(&el, &cx).expect("content lowers").node;
    compute_layout(&mut node, EW, EH).unwrap();
    node
}

/// THE BLADE PATH (fixed): paint the grammar into a STANDALONE surface with the
/// backdrop-preserving mode (leg a), then composite it over the stage via a `raster()` node
/// (leg b) — the topology the blade / info panes use.
fn blade_path(node: &Node, stage_bg: Color) -> Surface {
    let mut sub = Surface::new(EW, EH); // the opaque Cell::default floor a grammar paints onto
    paint_over_backdrop(node, &mut sub);
    let mut root = Node::stack()
        .width(f32::from(EW))
        .height(f32::from(EH))
        .child(Node::surface(Arc::new(stage(stage_bg))))
        .child(Node::raster(sub));
    compute_layout(&mut root, EW, EH).unwrap();
    let mut out = Surface::new(EW, EH);
    paint(&root, &mut out);
    out
}

/// THE MAIN COMPOSITOR PATH: the compiled element is a direct child over the stage, with no
/// standalone sub-surface between — the path d249f17 already fixed (positive control).
fn main_path(node: Node, stage_bg: Color) -> Surface {
    let mut root = Node::stack()
        .width(f32::from(EW))
        .height(f32::from(EH))
        .child(Node::surface(Arc::new(stage(stage_bg))))
        .child(node);
    compute_layout(&mut root, EW, EH).unwrap();
    let mut out = Surface::new(EW, EH);
    paint(&root, &mut out);
    out
}

/// Locate the first cell carrying glyph `g`.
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

const ADAPTERS: [ColorDepth; 2] = [ColorDepth::TrueColor, ColorDepth::Ansi256];

// A blade-interior label (a nav label / info-pane text cell), optionally marked at the
// element level to ride the backdrop; and its deliberate-chrome twin (unmarked = Default
// Paint), the keep-control.
fn blade_label(backdrop: bool) -> Element<Msg> {
    let l: Element<Msg> = label("BLADE");
    if backdrop {
        l.over_backdrop()
    } else {
        l
    }
}

// A composite whose text is INTERIOR (nested under a column), with NO element-level
// over_backdrop — standing for a grammar body whose per-cell Norton text a consumer cannot
// reach with `Element::over_backdrop`. `Node::over_backdrop_text` must reach it.
fn blade_body() -> Element<Msg> {
    column::<Msg>().child(text::<Msg>("WIDGET"))
}

// ---------------------------------------------------------------------------
// GREEN control (positive): the SAME over_backdrop label rides the stage in the MAIN
// compositor path (no standalone sub-surface). Proves the capability and the harness are
// real, isolating the RED failure to the blade (standalone + raster) topology. Passes today.
// ---------------------------------------------------------------------------
#[test]
fn over_backdrop_label_rides_the_stage_in_the_main_compositor() {
    for depth in ADAPTERS {
        let node = lower(rail_skin(), depth, blade_label(true));
        let s = main_path(node, STAGE_A);
        let (bx, by) = find_glyph(&s, "B");
        let cell = s.get(bx, by).unwrap();
        assert_eq!(
            cell.style.bg,
            Some(STAGE_A),
            "{depth:?}: in the main compositor an over_backdrop label rides the stage"
        );
        assert!(!cell.keep_bg, "{depth:?}: resolved at output");
    }
}

// ---------------------------------------------------------------------------
// GREEN control (keep-control): a PLAIN (Default = Paint) blade label stays opaque through
// the blade path even under `paint_over_backdrop` — its per-cell surface background is NOT
// the stage. This is the deliberate chrome (status / header / footer) that must remain
// byte-identical, and it proves the probe detects an opaque block, and that the new paint
// mode does not blanket-inherit. Passes today, and must keep passing after the fix.
// ---------------------------------------------------------------------------
#[test]
fn plain_blade_label_stays_opaque_through_the_standalone_raster_path() {
    for depth in ADAPTERS {
        let node = lower(rail_skin(), depth, blade_label(false));
        let s = blade_path(&node, STAGE_A);
        let (bx, by) = find_glyph(&s, "B");
        let bg = s.get(bx, by).unwrap().style.bg;
        assert!(
            bg.is_some(),
            "{depth:?}: a plain blade label paints an opaque cell"
        );
        assert_ne!(
            bg,
            Some(STAGE_A),
            "{depth:?}: Default=Paint stays opaque chrome through the blade path, not the stage"
        );
    }
}

// ---------------------------------------------------------------------------
// GREEN control (leg b-source, structural): `Node::over_backdrop_text` marks every INTERIOR
// text node `Inherit` (reaching cells an outer `Element::over_backdrop` cannot), while every
// non-text node stays `Paint`. A no-op before the transform. Proves the node transform is
// real and correctly scoped; green the moment the API exists.
// ---------------------------------------------------------------------------
#[test]
fn over_backdrop_text_marks_only_interior_text_nodes() {
    fn tally(node: &Node, text_inherit: &mut u32, text_paint: &mut u32, nontext_inherit: &mut u32) {
        let is_text = matches!(
            node.kind,
            NodeKind::Text { .. } | NodeKind::RichText { .. } | NodeKind::TextInput { .. }
        );
        match (is_text, node.background_intent) {
            (true, BackgroundIntent::Inherit) => *text_inherit += 1,
            (true, BackgroundIntent::Paint) => *text_paint += 1,
            (false, BackgroundIntent::Inherit) => *nontext_inherit += 1,
            (false, BackgroundIntent::Paint) => {}
        }
        for child in &node.children {
            tally(child, text_inherit, text_paint, nontext_inherit);
        }
    }

    let cx = BuildCx::new(rail_skin(), env(ColorDepth::TrueColor));
    let raw = compile(&blade_body(), &cx).expect("body lowers").node;

    // Before: no text is inherit (Default = Paint everywhere), and the text IS interior
    // (nested, not the root) so an outer-node intent could not have reached it.
    let (mut ti, mut tp, mut ni) = (0, 0, 0);
    tally(&raw, &mut ti, &mut tp, &mut ni);
    assert_eq!(ti, 0, "default body has no inherit text");
    assert!(tp >= 1, "the body has at least one text node");
    assert!(
        !matches!(
            raw.kind,
            NodeKind::Text { .. } | NodeKind::RichText { .. } | NodeKind::TextInput { .. }
        ),
        "the body's text is interior, under a container — not the root node"
    );

    // After: every text node is inherit; no non-text node was touched.
    let marked = raw.over_backdrop_text();
    let (mut ti, mut tp, mut ni) = (0, 0, 0);
    tally(&marked, &mut ti, &mut tp, &mut ni);
    assert!(ti >= 1, "over_backdrop_text marks interior text Inherit");
    assert_eq!(tp, 0, "no text node left as Paint");
    assert_eq!(ni, 0, "over_backdrop_text never marks a non-text node");
}

// ---------------------------------------------------------------------------
// GUARD (leg a; authored RED, green since the W1 fix): through the BLADE PATH an
// over_backdrop label must ride the stage. Before W1, painting into the opaque standalone
// floor consumed the keep_bg flag (resolved to Color::Reset) before the raster blit, so the
// cell landed opaque and A == B (both Reset), riding neither stage. `paint_over_backdrop`
// preserves the flag over the bare floor; this now passes and guards against regression.
// ---------------------------------------------------------------------------
#[test]
fn over_backdrop_blade_label_rides_the_stage_through_the_blade_path() {
    for depth in ADAPTERS {
        let a = blade_path(&lower(rail_skin(), depth, blade_label(true)), STAGE_A);
        let b = blade_path(&lower(rail_skin(), depth, blade_label(true)), STAGE_B);
        let (bx, by) = find_glyph(&a, "B");
        let abg = a.get(bx, by).unwrap().style.bg;
        let bbg = b.get(bx, by).unwrap().style.bg;
        assert_eq!(
            abg,
            Some(STAGE_A),
            "{depth:?}: an over_backdrop blade cell must ride stage A through the raster path"
        );
        assert_ne!(
            abg, bbg,
            "{depth:?}: the blade-interior background must track the stage beneath it (A != B)"
        );
        assert!(
            !a.get(bx, by).unwrap().keep_bg,
            "{depth:?}: resolved at output, no dangling inherit"
        );
    }
}

// ---------------------------------------------------------------------------
// GUARD (leg b-source, end-to-end; authored RED, green since the W1 fix): a grammar-INTERIOR
// text cell (unreachable by an outer Element::over_backdrop) must ride the stage once marked
// with `Node::over_backdrop_text` and painted through the blade path. Before W1, even with the
// node marked Inherit the standalone paint consumed the flag against the opaque floor, so the
// interior cell landed opaque (A == B). It takes BOTH legs — over_backdrop_text to carry the
// intent to the interior cell, and paint_over_backdrop to preserve it to the blit — so this is
// the end-to-end regression guard for the two legs together.
// ---------------------------------------------------------------------------
#[test]
fn over_backdrop_text_interior_rides_the_stage_through_the_blade_path() {
    for depth in ADAPTERS {
        let a = blade_path(
            &lower(rail_skin(), depth, blade_body()).over_backdrop_text(),
            STAGE_A,
        );
        let b = blade_path(
            &lower(rail_skin(), depth, blade_body()).over_backdrop_text(),
            STAGE_B,
        );
        let (gx, gy) = find_glyph(&a, "W"); // "WIDGET"
        let abg = a.get(gx, gy).unwrap().style.bg;
        let bbg = b.get(gx, gy).unwrap().style.bg;
        assert_eq!(
            abg,
            Some(STAGE_A),
            "{depth:?}: an interior body text cell must ride stage A once over_backdrop_text + \
             paint_over_backdrop land"
        );
        assert_ne!(
            abg, bbg,
            "{depth:?}: the interior background must track the stage beneath it (A != B)"
        );
        assert!(
            !a.get(gx, gy).unwrap().keep_bg,
            "{depth:?}: resolved at output, no dangling inherit"
        );
    }
}

// ===========================================================================
// W2 — the LIVING pane (main-compositor Element path), seam #146 follow-on.
// ===========================================================================

// ---------------------------------------------------------------------------
// W2 GAP control (proves the hole, stable truth green before and after): the EXISTING
// `Element::over_backdrop` lowers to the OUTER node only, so a grammar body's INTERIOR text
// keeps its skin-baked opaque surface background and does NOT ride the stage in the main
// compositor. This is the exact gap W2 closes, and it calibrates the probe: `Element::over_backdrop`
// is not a silent substitute for `over_backdrop_text` on interior text.
// ---------------------------------------------------------------------------
#[test]
fn element_over_backdrop_does_not_reach_interior_text_in_the_main_compositor() {
    for depth in ADAPTERS {
        let node = lower(rail_skin(), depth, blade_body().over_backdrop());
        let s = main_path(node, STAGE_A);
        let (gx, gy) = find_glyph(&s, "W"); // interior "WIDGET"
        let bg = s.get(gx, gy).unwrap().style.bg;
        assert!(
            bg.is_some(),
            "{depth:?}: interior text under Element::over_backdrop still paints an opaque cell"
        );
        assert_ne!(
            bg,
            Some(STAGE_A),
            "{depth:?}: Element::over_backdrop (outer-node only) cannot reach interior Norton text — \
             it stays opaque baked surface, not the stage"
        );
    }
}

// ---------------------------------------------------------------------------
// W2 GUARD (authored RED, green since the W2 fix): the Living path. A grammar-INTERIOR text
// cell marked with the ELEMENT-level `Element::over_backdrop_text` must ride the stage once the
// element tree is composited by the MAIN compositor (no standalone surface, no raster) — the
// topology the Human-Chat pane actually uses. Before the W2 compile-lowering landed, the element
// flag was set but nothing consumed it (the main compositor saw the opaque baked surface), so the
// interior cell stayed opaque and A == B. `Element::over_backdrop_text` lowering to
// `node.over_backdrop_text()` carries the intent to the interior cell; the Inherit-aware main
// compositor then rides the stage with no floor-deferral. This is the W2 end-to-end regression guard.
// ---------------------------------------------------------------------------
#[test]
fn element_over_backdrop_text_rides_the_stage_through_the_main_compositor() {
    for depth in ADAPTERS {
        let a = main_path(
            lower(rail_skin(), depth, blade_body().over_backdrop_text()),
            STAGE_A,
        );
        let b = main_path(
            lower(rail_skin(), depth, blade_body().over_backdrop_text()),
            STAGE_B,
        );
        let (gx, gy) = find_glyph(&a, "W"); // interior "WIDGET"
        let abg = a.get(gx, gy).unwrap().style.bg;
        let bbg = b.get(gx, gy).unwrap().style.bg;
        assert_eq!(
            abg,
            Some(STAGE_A),
            "{depth:?}: an interior body text cell must ride stage A through the main compositor \
             once Element::over_backdrop_text lowers to the interior nodes"
        );
        assert_ne!(
            abg, bbg,
            "{depth:?}: the interior background must track the stage beneath it (A != B)"
        );
        assert!(
            !a.get(gx, gy).unwrap().keep_bg,
            "{depth:?}: resolved at output, no dangling inherit"
        );
    }
}
