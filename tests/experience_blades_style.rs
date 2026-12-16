//! #369: Blades colours from a consumer palette or skin.
//!
//! The default palette must preserve the visible cells and the compositor's
//! flags from the pre-#369 output. Version 1 observations were replayed from
//! 220e3e5 through the same fixture and compared cell by cell. The styled
//! tests use a synthetic one-hue skin, so every colour Blades paints must carry
//! that hue's signature (`g == b`), which the procedural palette never does.

use gibson::capability::ColorDepth;
use gibson::cell::{Color, Theme};
use gibson::ui::experience::{
    Action, Blades, BladesStyle, Content, Destination, Experience, Fallback, Grammar, Item,
    PresentationState,
};
use gibson::ui::skin::{DepthPalette, Skin, UiEnvironment};
use gibson::ui::MotionPreference;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
struct Msg(u32);

fn fixture() -> Experience<Msg> {
    let items: Vec<Item<Msg>> = (0..7)
        .map(|i| {
            Item::new(format!("i{i}"), format!("UNDERWAY · job {i}"))
                .subtitle(format!("detail {i}"))
                .action(Action::new(format!("open-{i}"), "Open", Msg(i)))
        })
        .collect();
    let prose = |s: &str| Content::Prose(vec![s.to_string()]);
    Experience::new("SYNTHETIC")
        .destination(Destination::new("chat", "Chat", prose("conversation")))
        .destination(Destination::new(
            "tasks",
            "Tasks",
            Content::Collection(items),
        ))
        .destination(Destination::new("memory", "Memory", prose("memory")))
        .destination(Destination::new("beings", "Beings", prose("beings")))
}

fn env(width: u16, height: u16, color_depth: ColorDepth) -> UiEnvironment {
    UiEnvironment {
        width,
        height,
        color_depth,
        ..UiEnvironment::default()
    }
}

/// Paint one settled frame through compile -> layout -> paint.
fn paint(grammar: &mut dyn Grammar<Msg>, e: &UiEnvironment) -> gibson::Surface {
    let experience = fixture();
    let mut state = PresentationState::new(&experience);
    use gibson::ui::element::Key;
    assert!(state.activate(&experience, &Key::named("tasks")));
    assert!(state.select(&experience, &Key::named("i2")));
    // Present twice so the stack spring is initialized and settled on `tasks`.
    let _ = grammar.present(&experience, &state, e, Duration::ZERO);
    let presented = grammar.present(&experience, &state, e, Duration::from_secs(5));
    let cx = gibson::ui::BuildCx::new(gibson::ui::skins::BLACK_ICE, *e);
    let mut node = gibson::ui::compile(&presented.element, &cx)
        .expect("lowers")
        .node;
    gibson::compute_layout(&mut node, e.width, e.height).unwrap();
    let mut surface = gibson::Surface::new(e.width, e.height);
    gibson::paint(&node, &mut surface);
    surface
}

/// Explicit V1 wire values, independent of the enum declaration and Debug output.
fn put_color(color: Option<Color>, out: &mut Vec<u8>) {
    match color {
        None => out.push(0),
        Some(Color::Reset) => out.push(1),
        Some(Color::Black) => out.push(2),
        Some(Color::Red) => out.push(3),
        Some(Color::Green) => out.push(4),
        Some(Color::Yellow) => out.push(5),
        Some(Color::Blue) => out.push(6),
        Some(Color::Magenta) => out.push(7),
        Some(Color::Cyan) => out.push(8),
        Some(Color::White) => out.push(9),
        Some(Color::BrightBlack) => out.push(10),
        Some(Color::BrightRed) => out.push(11),
        Some(Color::BrightGreen) => out.push(12),
        Some(Color::BrightYellow) => out.push(13),
        Some(Color::BrightBlue) => out.push(14),
        Some(Color::BrightMagenta) => out.push(15),
        Some(Color::BrightCyan) => out.push(16),
        Some(Color::BrightWhite) => out.push(17),
        Some(Color::Ansi256(i)) => out.extend([18, i]),
        Some(Color::Rgb(r, g, b)) => out.extend([19, r, g, b]),
    }
}

/// V1 cell observation. Width and height precede length-prefixed glyphs,
/// color tags and style flags. Blit-only metadata is checked independently.
fn visible_cells_v1(surface: &gibson::Surface) -> Vec<u8> {
    let mut out = b"LG-VISIBLE-CELLS\x01".to_vec();
    out.extend(surface.width.to_le_bytes());
    out.extend(surface.height.to_le_bytes());
    for cell in &surface.cells {
        let glyph = cell.glyph.grapheme.as_bytes();
        out.extend((glyph.len() as u64).to_le_bytes());
        out.extend(glyph);
        out.push(cell.glyph.display_width);
        let style = cell.style;
        put_color(style.fg, &mut out);
        put_color(style.bg, &mut out);
        out.extend([
            u8::from(cell.is_continuation),
            u8::from(style.bold),
            u8::from(style.dim),
            u8::from(style.italic),
            u8::from(style.underline),
            u8::from(style.reverse),
        ]);
    }
    out
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn visible_hash(surface: &gibson::Surface) -> u64 {
    fnv(&visible_cells_v1(surface))
}

fn legacy_blit_flags_hash(surface: &gibson::Surface) -> u64 {
    let flags: Vec<u8> = surface
        .cells
        .iter()
        .flat_map(|cell| [u8::from(cell.transparent), u8::from(cell.style_only)])
        .collect();
    fnv(&flags)
}

fn assert_observation(surface: &gibson::Surface, case: usize, label: &str) {
    assert_eq!(
        visible_hash(surface),
        VISIBLE_GOLDEN[case],
        "{label}: visible cell projection"
    );
    assert_eq!(
        legacy_blit_flags_hash(surface),
        BLIT_GOLDEN[case],
        "{label}: legacy compositing flags"
    );
    assert!(
        surface.cells.iter().all(|cell| !cell.keep_bg),
        "{label}: no unconsumed background inheritance"
    );
}

const CASES: [(u16, u16, ColorDepth); 4] = [
    (120, 40, ColorDepth::TrueColor),
    (80, 24, ColorDepth::TrueColor),
    (80, 24, ColorDepth::Ansi256),
    (80, 24, ColorDepth::Mono),
];

const VISIBLE_GOLDEN: [u64; 4] = [
    0xe5fb_7412_93d4_8ee1,
    0x7b0f_25e2_f571_70cd,
    0xe07f_fa8d_d85c_10e4,
    0x7021_adcc_f5db_72aa,
];

const BLIT_GOLDEN: [u64; 4] = [
    0x1679_c52c_d507_5125,
    0xad18_06b0_1441_cf25,
    0xad18_06b0_1441_cf25,
    0xad18_06b0_1441_cf25,
];

#[test]
fn default_and_procedural_style_match_the_pre_369_frames() {
    for (case, (w, h, d)) in CASES.into_iter().enumerate() {
        let e = env(w, h, d);
        assert_observation(&paint(&mut Blades::new(), &e), case, "Blades::new");
        assert_observation(
            &paint(&mut Blades::with_style(BladesStyle::procedural()), &e),
            case,
            "procedural style",
        );
        assert_eq!(BladesStyle::default(), BladesStyle::procedural());
    }
}

#[test]
fn golden_observation_detects_visible_change_and_checks_metadata_separately() {
    let frame = paint(&mut Blades::new(), &env(80, 24, ColorDepth::TrueColor));
    assert_observation(&frame, 1, "positive control");

    let mut mutated = frame.clone();
    let cell = mutated
        .cells
        .iter_mut()
        .find(|cell| cell.style.bg.is_some())
        .unwrap();
    cell.style.bg = Some(if cell.style.bg == Some(Color::Red) {
        Color::Green
    } else {
        Color::Red
    });
    assert_ne!(visible_hash(&frame), visible_hash(&mutated));
    assert_eq!(
        legacy_blit_flags_hash(&frame),
        legacy_blit_flags_hash(&mutated)
    );

    let mut mutated = frame.clone();
    mutated.cells[0].transparent = !mutated.cells[0].transparent;
    assert_eq!(visible_hash(&frame), visible_hash(&mutated));
    assert_ne!(
        legacy_blit_flags_hash(&frame),
        legacy_blit_flags_hash(&mutated)
    );
}

/// A synthetic one-hue (red) skin: every colour has `g == b`.
fn red_theme(scale: u8) -> Theme {
    let c = |r: u8, gb: u8| Color::Rgb(r, gb / scale, gb / scale);
    Theme {
        text: c(255, 236),
        text_muted: c(200, 150),
        accent: c(220, 30),
        success: c(120, 60),
        warning: c(240, 120),
        error: c(255, 0),
        border: c(90, 20),
        rail: c(150, 20),
        code: c(240, 200),
        bg: c(16, 0),
    }
}

fn red_skin() -> Skin {
    Skin {
        name: "synthetic-red",
        palette: red_theme(1),
        surface: Color::Rgb(40, 8, 8),
        well: Color::Rgb(24, 4, 4),
        ansi16: None,
        ansi256: None,
        ..gibson::ui::skins::BLACK_ICE
    }
}

/// Every RGB colour in the raster rows (all but the footer row, which the
/// lowering skin paints).
fn raster_rgbs(surface: &gibson::Surface) -> Vec<(u8, u8, u8)> {
    let mut out = Vec::new();
    for y in 0..surface.height.saturating_sub(1) {
        for x in 0..surface.width {
            let cell = surface.get(x, y).unwrap();
            for c in [cell.style.fg, cell.style.bg].into_iter().flatten() {
                if let Color::Rgb(r, g, b) = c {
                    out.push((r, g, b));
                }
            }
        }
    }
    out
}

#[test]
fn a_skinned_stack_paints_only_in_the_skin_hue() {
    let e = env(120, 40, ColorDepth::TrueColor);
    let procedural = raster_rgbs(&paint(&mut Blades::new(), &e));
    assert!(
        procedural.iter().any(|&(_, g, b)| g != b),
        "control: the procedural palette is not red-only"
    );
    for (name, mut grammar) in [
        ("with_skin", Blades::with_skin(red_skin())),
        (
            "with_style(from_skin)",
            Blades::with_style(BladesStyle::from_skin(&red_skin(), ColorDepth::TrueColor)),
        ),
    ] {
        let styled = raster_rgbs(&paint(&mut grammar, &e));
        assert!(styled.len() > 1000, "{name}: the stack is painted in RGB");
        let off: Vec<_> = styled.iter().filter(|&&(_, g, b)| g != b).collect();
        assert!(
            off.is_empty(),
            "{name}: colours outside the skin hue: {off:?}"
        );
        // The plane bodies are surface tinted toward accent: red-dominant.
        assert!(styled.iter().filter(|&&(r, g, _)| r > g).count() > styled.len() / 2);
    }
}

#[test]
fn style_fields_reach_the_frame() {
    let e = env(120, 40, ColorDepth::TrueColor);
    let mut style = BladesStyle::from_skin(&red_skin(), ColorDepth::TrueColor);
    let base = visible_hash(&paint(&mut Blades::with_style(style.clone()), &e));
    style.ink = (255, 255, 255);
    let inked = visible_hash(&paint(&mut Blades::with_style(style.clone()), &e));
    assert_ne!(base, inked, "ink changes the text colour");
    style.planes = vec![(10, 60, 60)];
    let planed = visible_hash(&paint(&mut Blades::with_style(style.clone()), &e));
    assert_ne!(inked, planed, "planes change the plane fill");
    style.planes.clear();
    let procedural_planes = visible_hash(&paint(&mut Blades::with_style(style), &e));
    assert_ne!(
        planed, procedural_planes,
        "empty planes fall back to procedural hues"
    );
}

#[test]
fn a_skin_palette_follows_its_depth_overrides() {
    // An explicit ansi256 palette in a second hue (blue: r == g).
    let blue = |r: u8, b: u8| Color::Rgb(r, r, b);
    let ansi256 = DepthPalette {
        palette: Theme {
            text: blue(230, 255),
            text_muted: blue(150, 200),
            accent: blue(30, 220),
            rail: blue(20, 150),
            bg: blue(0, 16),
            ..red_theme(1)
        },
        surface: blue(8, 40),
        well: blue(4, 24),
    };
    let skin = Skin {
        ansi256: Some(ansi256),
        ..red_skin()
    };
    let grammar = Blades::with_skin(skin);
    assert_eq!(
        grammar.resolved_style(ColorDepth::Ansi256),
        BladesStyle::from_palette(&ansi256)
    );
    assert_eq!(
        grammar.resolved_style(ColorDepth::TrueColor),
        BladesStyle::from_skin(&red_skin(), ColorDepth::TrueColor)
    );
    let s = grammar.resolved_style(ColorDepth::Ansi256);
    assert!(s.planes.iter().all(|&(r, g, b)| r == g && b > r));
}

#[test]
fn mono_ignores_the_style() {
    // Mono paints the procedural palette whatever the style, so the frame is the
    // pre-#369 golden even for a skin and for an inverted (light) explicit style.
    let e = env(80, 24, ColorDepth::Mono);
    let mut light = BladesStyle::from_skin(&red_skin(), ColorDepth::TrueColor);
    light.background = (250, 250, 250);
    light.planes = vec![(240, 240, 240)];
    for (name, mut grammar) in [
        ("with_skin", Blades::with_skin(red_skin())),
        ("light style", Blades::with_style(light)),
    ] {
        assert_observation(&paint(&mut grammar, &e), 3, name);
    }
}

#[test]
fn reset_colours_fall_back_to_procedural_values() {
    let palette = DepthPalette {
        palette: Theme::default(), // text and bg are Color::Reset
        surface: Color::Reset,
        well: Color::Reset,
    };
    let s = BladesStyle::from_palette(&palette);
    let p = BladesStyle::procedural();
    assert_eq!(s.background, p.background);
    assert_eq!(s.ink, p.ink);
}

#[test]
fn styling_never_changes_semantics() {
    let experience = fixture();
    let mut state = PresentationState::new(&experience);
    use gibson::ui::element::Key;
    assert!(state.activate(&experience, &Key::named("tasks")));
    for e in [
        env(120, 40, ColorDepth::TrueColor),
        env(80, 24, ColorDepth::Ansi16),
        env(60, 9, ColorDepth::Mono),
    ] {
        let a = Blades::new().present(&experience, &state, &e, Duration::ZERO);
        let b = Blades::with_skin(red_skin()).present(&experience, &state, &e, Duration::ZERO);
        assert_eq!(a.receipt, b.receipt);
        assert_eq!(a.demand, b.demand);
    }
}

#[test]
fn a_skinned_blades_works_inside_the_fallback() {
    let experience = fixture();
    let state = PresentationState::new(&experience);
    let mut fallback: Fallback<Msg> = Fallback::new(Box::new(Blades::with_skin(red_skin())));
    let wide = UiEnvironment {
        motion: MotionPreference::Full,
        ..env(120, 40, ColorDepth::TrueColor)
    };
    assert_eq!(
        fallback
            .present(&experience, &state, &wide, Duration::ZERO)
            .receipt
            .style,
        "BLADES"
    );
    let narrow = env(40, 15, ColorDepth::TrueColor);
    assert_eq!(
        fallback
            .present(&experience, &state, &narrow, Duration::ZERO)
            .receipt
            .style,
        "STANDARD"
    );
}
