mod fixture;

use fixture::Fixture;
use gibson::input::{Event, KeyCode};
use gibson::ui::{skins, App, AppEvent, Control, MotionPreference};

fn terminal() -> std::io::Result<()> {
    let state = App::fullscreen()
        .skin(skins::BLACK_ICE)
        .motion(MotionPreference::None)
        .run(
            Fixture::new(),
            |fixture, event| match event {
                AppEvent::Action(message) => fixture.apply(message),
                AppEvent::Input(Event::Key(key)) if key.code == KeyCode::Esc => Control::Quit,
                _ => Control::Continue,
            },
            |fixture, cx| fixture.tree(cx.environment.width >= 88),
        )?;
    eprintln!("{}", state.receipt());
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mode = std::env::args().nth(1);
    match mode.as_deref() {
        Some("--terminal") => terminal().map_err(Into::into),
        #[cfg(all(feature = "x11", target_os = "linux"))]
        Some("--native" | "--two-views") => {
            let fixture = Fixture::new();
            let fixture = if mode.as_deref() == Some("--two-views") { fixture.with_two_views() } else { fixture };
            let state = gibson_world_desktop::run(fixture)?;
            eprintln!("{}", state.receipt());
            Ok(())
        }
        _ => Err(
            "usage: gibson-world-desktop --terminal | --native | --two-views (native modes require Linux and the x11 feature)".into(),
        ),
    }
}
