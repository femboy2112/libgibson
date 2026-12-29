use gibson::ui::native::layout::{
    arrange, LayoutMetrics, NativeDisplayList, PlacedNode, TextWidth,
};
use gibson::ui::native::{NativeFrameId, NativeScene, NativeViewportPosition};
use gibson::ui::{
    button, column, modal, panel, screen, skins, stack, text, viewport, Element, Key,
    UiEnvironment, UiRuntime,
};
use std::time::Duration;

fn layout<'a>(tree: &'a NativeScene<'a>, width: u32) -> NativeDisplayList<'a, 'a> {
    arrange(
        tree,
        (width, 220),
        LayoutMetrics::default(),
        |_, text, width| {
            let natural = text.chars().count() as f32 * 8.0;
            let maximum = match width {
                TextWidth::Intrinsic => natural,
                TextWidth::MinContent => 8.0,
                TextWidth::Wrapped(width) => width.max(8.0),
            };
            (
                natural.min(maximum),
                20.0 * (natural / maximum).ceil().max(1.0),
            )
        },
    )
    .unwrap()
}

fn frame<'a>(runtime: &mut UiRuntime<u8>, tree: &'a Element<u8>) -> NativeScene<'a> {
    runtime
        .native_frame(
            tree,
            UiEnvironment::default(),
            Duration::ZERO,
            NativeFrameId {
                view: 2,
                revision: 1,
            },
        )
        .unwrap()
}

fn item<'a, 'b, 'c>(list: &'a NativeDisplayList<'b, 'c>, key: &str) -> &'a PlacedNode<'b, 'c> {
    list.items()
        .iter()
        .find(|item| item.node.key.as_ref() == Some(&Key::named(key)))
        .unwrap()
}

fn scroll_fixture(position: NativeViewportPosition) -> Element<u8> {
    screen().child(
        viewport(0, 99)
            .key("document")
            .height(3)
            .native_scroll(position)
            .on_event(|_| 9)
            .child(column().gap(0).children([
                button("First").key("zα").height(2).on_press(1),
                button("Second").key("q2?").height(2).on_press(2),
                button("Third").key("/γ").height(2).on_press(3),
                button("Fourth").key("last").height(2).on_press(4),
            ])),
    )
}

#[test]
fn native_viewport_wheel_and_page_share_clamped_painted_geometry() {
    let mut runtime = UiRuntime::new(skins::BLACK_ICE);
    let tree = scroll_fixture(NativeViewportPosition::Offset(900));
    let scene = frame(&mut runtime, &tree);
    let list = layout(&scene, 400);
    let viewport = item(&list, "document").viewport.as_ref().unwrap();
    assert_eq!((viewport.offset, viewport.max_offset), (100, 100));
    let map = list.hit_map().unwrap();
    assert!(!map.is_visible(&Key::named("zα")) && !map.is_visible(&Key::named("q2?")));
    assert_eq!(map.target_at(2, 0), Some(&Key::named("/γ")));
    assert_eq!(map.target_at(2, 59), Some(&Key::named("last")));
    assert_eq!(map.target_at(2, 60), None);
    assert!(runtime.scroll_native(&map, 2, 60, -40).is_none());
    assert!(runtime.scroll_native(&map, 2, 2, 40).is_none());
    let motion = runtime.scroll_native(&map, 2, 2, -40).unwrap();
    assert_eq!((motion.offset, motion.max_offset), (60, 100));
    assert_eq!(
        motion.position,
        NativeViewportPosition::Anchor {
            key: Key::named("q2?"),
            offset: 20,
            fallback: 60,
        }
    );
    assert_eq!(runtime.focus(), Some(&Key::named("document")));
    assert_eq!(runtime.page_native(&map, false).unwrap().offset, 40);
    let tree = scroll_fixture(motion.position);
    let scene = frame(&mut runtime, &tree);
    let next = layout(&scene, 400).hit_map().unwrap();
    assert!(runtime.scroll_native(&map, 2, 2, -40).is_none());
    assert!(runtime.page_native(&map, false).is_none());
    assert_eq!(next.target_at(2, 0), Some(&Key::named("q2?")));
}

#[test]
fn native_viewport_anchor_tracks_block_across_reflow_and_eviction() {
    let tree = |position: NativeViewportPosition| {
        screen().child(
            viewport(0, 0)
                .key("document")
                .height(3)
                .native_scroll(position)
                .child(column().gap(0).children([
                    text("Mixed long line · 段落 ".repeat(8)).key("leading"),
                    button("Anchor").key("mζ").height(2).on_press(1),
                    text("Trailing text").height(7),
                ])),
        )
    };
    let mut runtime = UiRuntime::new(skins::BLACK_ICE);
    let anchored = tree(NativeViewportPosition::Anchor {
        key: Key::named("mζ"),
        offset: 7,
        fallback: 22,
    });
    let scene = frame(&mut runtime, &anchored);
    let wide = layout(&scene, 480);
    let narrow = layout(&scene, 180);
    assert_eq!(item(&wide, "mζ").bounds.y, -7);
    assert_eq!(item(&narrow, "mζ").bounds.y, -7);
    let wide_offset = item(&wide, "document").viewport.as_ref().unwrap().offset;
    assert!(item(&narrow, "document").viewport.as_ref().unwrap().offset > wide_offset);
    let regrown = layout(&scene, 480);
    assert_eq!(
        item(&regrown, "document").viewport.as_ref().unwrap().offset,
        wide_offset
    );

    let evicted = tree(NativeViewportPosition::Anchor {
        key: Key::named("removed"),
        offset: i32::MAX,
        fallback: 22,
    });
    let scene = frame(&mut runtime, &evicted);
    assert_eq!(
        item(&layout(&scene, 480), "document")
            .viewport
            .as_ref()
            .unwrap()
            .offset,
        22
    );
    let tail = tree(NativeViewportPosition::Tail);
    let scene = frame(&mut runtime, &tail);
    let tail = layout(&scene, 480);
    let viewport = item(&tail, "document").viewport.as_ref().unwrap();
    assert_eq!(viewport.offset, viewport.max_offset);
}

#[test]
fn native_wheel_rejects_covered_disabled_and_background_modal_viewports() {
    let scroll = || scroll_fixture(NativeViewportPosition::Offset(0));
    let blocked = [
        scroll().disabled(true),
        stack().children([scroll(), panel("Opaque sibling")]),
        scroll().overlay(modal("Mode").child(button("Dismiss").on_press(3))),
    ];
    let mut runtime = UiRuntime::new(skins::BLACK_ICE);
    for tree in blocked {
        let scene = frame(&mut runtime, &tree);
        let list = layout(&scene, 400);
        let map = list.hit_map().unwrap();
        assert!(runtime.scroll_native(&map, 2, 2, 20).is_none());
    }
}
