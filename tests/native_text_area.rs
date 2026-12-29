use gibson::input::{Event, KeyCode, KeyEvent, KeyModifiers};
use gibson::ui::native::layout::{arrange, LayoutMetrics};
use gibson::ui::native::{NativeFrameId, NativeHitMap, NativeKind, NativeScene};
use gibson::ui::{button, column, skins, text_area, Element, Key, UiEnvironment, UiRuntime};
use gibson::TextAreaState;
use std::time::Duration;

#[derive(Clone, Debug)]
enum Action {
    Draft(TextAreaState),
    Submit,
    Shortcut,
    Unhandled,
}

fn tree(state: &TextAreaState) -> Element<Action> {
    column().children([
        text_area(state)
            .key("draft")
            .width(30)
            .rows(3)
            .on_area_edit(Action::Draft)
            .on_press(Action::Submit)
            .on_event(|event| match event {
                Event::Key(key)
                    if key.code == KeyCode::Enter && key.modifiers == KeyModifiers::CONTROL =>
                {
                    Action::Shortcut
                }
                _ => Action::Unhandled,
            }),
        button("Submit").key("submit").on_press(Action::Submit),
    ])
}

fn event(code: KeyCode, modifiers: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}

fn present(scene: &NativeScene<'_>) -> NativeHitMap {
    let display = arrange(scene, (640, 320), LayoutMetrics::default(), |_, text, _| {
        (120.0, text.lines().count() as f32 * 24.0)
    })
    .unwrap();
    NativeHitMap::new(scene, &display.targets()).unwrap()
}

#[test]
fn multiline_native_edit_has_no_implicit_submit_and_refuses_a_stale_frame() {
    let input = TextAreaState::with_text("one");
    let first = tree(&input);
    let mut runtime = UiRuntime::new(skins::BLACK_ICE);
    let frame = |revision| NativeFrameId { view: 4, revision };
    let scene = runtime
        .native_frame(&first, UiEnvironment::default(), Duration::ZERO, frame(1))
        .unwrap();
    assert!(matches!(
        scene.root.children[0].kind,
        NativeKind::TextArea(..)
    ));
    let display = arrange(
        &scene,
        (640, 320),
        LayoutMetrics::default(),
        |_, text, _| (120.0, text.lines().count() as f32 * 24.0),
    )
    .unwrap();
    let target = display
        .targets()
        .into_iter()
        .find(|target| target.key == Key::named("draft"))
        .unwrap();
    let map = NativeHitMap::new(&scene, &display.targets()).unwrap();
    let pointer = runtime.activate_native(&map, target.bounds.x + 2, target.bounds.y + 2);
    assert!(pointer.consumed && pointer.actions.is_empty());
    let enter = event(KeyCode::Enter, KeyModifiers::empty());
    let edited = runtime.handle_native_event(&map, &enter);
    let [Action::Draft(edited)] = edited.actions.as_slice() else {
        panic!("newline must only edit the draft");
    };
    assert_eq!(edited.text, "one\n");
    assert_eq!(input.text, "one");
    let stale = runtime.handle_native_event(&map, &Event::Paste("discard".into()));
    assert!(stale.consumed && stale.actions.is_empty());

    let second = tree(edited);
    let scene = runtime
        .native_frame(&second, UiEnvironment::default(), Duration::ZERO, frame(2))
        .unwrap();
    let map = present(&scene);
    let explicit = runtime.handle_native_event(&map, &event(KeyCode::Enter, KeyModifiers::CONTROL));
    assert!(matches!(explicit.actions.as_slice(), [Action::Shortcut]));
    let scene = runtime
        .native_frame(&second, UiEnvironment::default(), Duration::ZERO, frame(3))
        .unwrap();
    let map = present(&scene);
    let tab = runtime.handle_native_event(&map, &event(KeyCode::Tab, KeyModifiers::empty()));
    assert!(tab.consumed && tab.actions.is_empty());
    assert_eq!(runtime.focus(), Some(&Key::named("submit")));
    let submitted = runtime.handle_native_event(&map, &enter);
    assert!(matches!(submitted.actions.as_slice(), [Action::Submit]));
}

#[test]
fn textarea_layout_uses_visible_graphemes_and_submitted_caret() {
    let input = TextAreaState::with_text("one\ntwo\n界e\u{301}\nlast");
    let mut input = input;
    input.cursor_grapheme = 10;
    let tree = text_area::<Action>(&input).width(20).rows(2);
    let mut runtime = UiRuntime::new(skins::BLACK_ICE);
    let scene = runtime
        .native_frame(
            &tree,
            UiEnvironment::default(),
            Duration::ZERO,
            NativeFrameId {
                view: 9,
                revision: 1,
            },
        )
        .unwrap();
    let display = arrange(
        &scene,
        (320, 220),
        LayoutMetrics::default(),
        |_, text, _| (120.0, text.lines().count() as f32 * 24.0),
    )
    .unwrap();
    let label = display.items()[0].label.as_ref().unwrap();
    assert_eq!(label.text, "two \n界e\u{301} ");
    assert_eq!(label.caret, Some((1, "界e\u{301}".len())));
}
