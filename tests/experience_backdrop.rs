//! The opt-in grammars retain typed controls and let a host backdrop show in empty cells.

use gibson::ui::experience::{
    Action, Blades, Content, Destination, Experience, Grammar, Item, PresentationState, Presented,
    Standard,
};
use gibson::ui::{compile, skins, BuildCx, Key, UiEnvironment};
use gibson::{Cell, Color, Style, Surface};
use std::time::Duration;

const HOST_BACKDROP: Color = Color::Rgb(9, 27, 71);

fn fixture() -> Experience<()> {
    Experience::new("Synthetic")
        .destination(Destination::new(
            "reports",
            "Reports",
            Content::Collection(vec![
                Item::new("report", "Authoritative option").action(Action::new("open", "Open", ()))
            ]),
        ))
        .destination(Destination::new(
            "other",
            "Other",
            Content::Prose(vec!["Unused comparison".to_owned()]),
        ))
        .destination(Destination::new(
            "detail",
            "Detail",
            Content::Prose(vec!["An additional plane".to_owned()]),
        ))
}

fn paint(frame: &Presented<()>, env: UiEnvironment) -> Surface {
    let cx = BuildCx::new(skins::BLACK_ICE, env);
    let mut compiled = compile(&frame.element.clone().height(env.height), &cx).expect("lowers");
    assert!(compiled.keys.contains_key(&Key::named("open")));
    gibson::compute_layout(&mut compiled.node, env.width, env.height).expect("lays out");
    let mut surface = Surface::new(env.width, env.height);
    surface.fill_rect(surface.area(), Cell::space(Style::new().bg(HOST_BACKDROP)));
    gibson::paint(&compiled.node, &mut surface);
    surface
}

#[test]
fn standard_backdrop_lifts_screen_and_empty_panel_cells() {
    let experience = fixture();
    let state = PresentationState::new(&experience);
    let env = UiEnvironment {
        width: 72,
        height: 22,
        ..UiEnvironment::default()
    };
    let plain = Standard.present(&experience, &state, &env, Duration::ZERO);
    let inherited = Standard.present_on_backdrop(&experience, &state, &env, Duration::ZERO);
    assert_eq!(plain.receipt, inherited.receipt);

    let plain = paint(&plain, env);
    let inherited = paint(&inherited, env);
    assert_ne!(plain.get(0, 0).unwrap().style.bg, Some(HOST_BACKDROP));
    assert_eq!(inherited.get(0, 0).unwrap().style.bg, Some(HOST_BACKDROP));
    let panel_color = Some(skins::BLACK_ICE.resolve(&env).surface);
    assert!(plain.cells.iter().zip(&inherited.cells).any(|(a, b)| {
        a.glyph.grapheme.as_str() == " "
            && a.style.bg == panel_color
            && b.style.bg == Some(HOST_BACKDROP)
    }));
    assert!(inherited
        .to_visible_lines()
        .join("\n")
        .contains("Authoritative option"));
}

#[test]
fn blades_backdrop_exposes_unoccupied_raster_cells_without_erasing_blades() {
    let experience = fixture();
    let state = PresentationState::new(&experience);
    let env = UiEnvironment {
        width: 120,
        height: 40,
        ..UiEnvironment::default()
    };
    let ground = Blades::new().resolved_style(env.color_depth).background;
    let ground = Some(Color::Rgb(ground.0, ground.1, ground.2));
    let plain = Blades::new().present(&experience, &state, &env, Duration::ZERO);
    let inherited = Blades::new().present_on_backdrop(&experience, &state, &env, Duration::ZERO);
    assert_eq!(plain.receipt, inherited.receipt);

    let plain = paint(&plain, env);
    let inherited = paint(&inherited, env);
    assert!(plain.cells.iter().zip(&inherited.cells).any(|(a, b)| {
        a.glyph.grapheme.as_str() == "▀"
            && a.style.bg == ground
            && a.style.fg == ground
            && b.style.bg == Some(HOST_BACKDROP)
    }));
    assert!(plain
        .cells
        .iter()
        .zip(&inherited.cells)
        .any(|(a, b)| { a.glyph.grapheme.as_str() == "▀" && a.style.bg != ground && a == b }));
    assert!(inherited
        .to_visible_lines()
        .join("\n")
        .contains("Authoritative option"));
}
