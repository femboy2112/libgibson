use crate::software::{Framebuffer, SoftwareRenderer};
use crate::DesktopWorld;
use gibson::input::{Event, KeyCode, KeyEvent, KeyModifiers};
use gibson::ui::native::{NativeFrameId, NativeHitMap};
use gibson::ui::{skins, Control, Key as TargetKey, MotionPreference, UiEnvironment, UiRuntime};
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

pub fn run<W: DesktopWorld + 'static>(world: W) -> Result<W, Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    let mut app = Desktop::new(world);
    event_loop.run_app(&mut app)?;
    match app.failure {
        Some(error) => Err(error),
        None => Ok(app.world),
    }
}

struct Display {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct Desktop<W: DesktopWorld> {
    world: W,
    runtime: UiRuntime<W::Action>,
    renderer: SoftwareRenderer,
    display: Option<Display>,
    presented: Option<NativeHitMap>,
    pointer: Option<PhysicalPosition<f64>>,
    pressed_target: Option<(NativeFrameId, TargetKey)>,
    activation_repeats: ActivationRepeats,
    modifiers: ModifiersState,
    composing: bool,
    focused: bool,
    start: Instant,
    next_poll: Instant,
    revision: u64,
    failure: Option<Box<dyn Error>>,
}

impl<W: DesktopWorld> Desktop<W> {
    fn new(world: W) -> Self {
        Self {
            world,
            runtime: UiRuntime::new(skins::BLACK_ICE),
            renderer: SoftwareRenderer::default(),
            display: None,
            presented: None,
            pointer: None,
            pressed_target: None,
            activation_repeats: ActivationRepeats::default(),
            modifiers: ModifiersState::empty(),
            composing: false,
            focused: false,
            start: Instant::now(),
            next_poll: Instant::now(),
            revision: 0,
            failure: None,
        }
    }

    fn create_display(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title(self.world.title())
            .with_inner_size(LogicalSize::new(1160, 700))
            .with_min_inner_size(LogicalSize::new(400, 236));
        let window = Rc::new(event_loop.create_window(attributes)?);
        window.set_ime_allowed(true);
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        self.display = Some(Display { window, surface });
        Ok(())
    }

    fn draw(&mut self) -> Result<(), Box<dyn Error>> {
        self.presented = None;
        self.runtime.invalidate_native_frame();
        let focus_request = self.world.take_focus_request();
        let Some(display) = self.display.as_mut() else {
            return Ok(());
        };
        let size = display.window.inner_size();
        let (Some(pixel_width), Some(pixel_height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        let scale = display.window.scale_factor();
        super::software::validate_dimensions(size.width, size.height, scale)?;
        let width = (f64::from(size.width) / scale) as u32;
        let height = (f64::from(size.height) / scale) as u32;
        let tree = self.world.tree(width >= 760 && height >= 430);
        let environment = UiEnvironment {
            motion: MotionPreference::None,
            ..UiEnvironment::default()
        };
        let next_revision = self.revision.saturating_add(1);
        let id = NativeFrameId {
            view: 1,
            revision: next_revision,
        };
        let scene = self
            .runtime
            .native_frame(&tree, environment, self.start.elapsed(), id)?;
        display.surface.resize(pixel_width, pixel_height)?;
        let mut buffer = display.surface.buffer_mut()?;
        let focused = self.focused;
        let runtime = &mut self.runtime;
        let repeats = &mut self.activation_repeats;
        self.renderer.set_heading_style(self.world.heading_style());
        let presented = self.renderer.render_with_focus(
            Framebuffer {
                pixels: &mut buffer,
                width: size.width,
                height: size.height,
                scale,
            },
            &scene,
            self.world.palette(),
            move |map| resolve_focus(runtime, map, focused, focus_request, repeats),
        )?;
        display.window.pre_present_notify();
        buffer.present()?;
        self.revision = next_revision;
        self.presented = Some(presented);
        Ok(())
    }

    fn pointer_position(&self) -> Option<(i32, i32)> {
        let position = self.pointer?;
        let factor = self.display.as_ref()?.window.scale_factor();
        Some((
            (position.x / factor).floor() as i32,
            (position.y / factor).floor() as i32,
        ))
    }

    fn apply(&mut self, event_loop: &ActiveEventLoop, messages: Vec<W::Action>) {
        for message in messages {
            if self.world.apply(message) == Control::Quit {
                self.presented = None;
                event_loop.exit();
                return;
            }
        }
        self.redraw(event_loop);
    }

    fn keyboard(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        let Some(map) = self.presented.as_ref().filter(|_| self.focused) else {
            return;
        };
        let page = match &event {
            Event::Key(key) if key.modifiers.is_empty() => match key.code {
                KeyCode::PageUp => self.runtime.page_native(map, false),
                KeyCode::PageDown => self.runtime.page_native(map, true),
                _ => None,
            },
            _ => None,
        };
        if let Some(action) = page.and_then(|scroll| self.world.scroll_action(scroll)) {
            self.apply(event_loop, vec![action]);
            return;
        }
        let outcome = self.runtime.handle_native_event(map, &event);
        if outcome.consumed || !outcome.actions.is_empty() {
            self.apply(event_loop, outcome.actions);
        }
    }

    fn wheel_action(&self, delta: MouseScrollDelta) -> Option<W::Action> {
        let (x, y) = self.pointer_position()?;
        let map = self.presented.as_ref()?;
        let delta = match delta {
            MouseScrollDelta::LineDelta(_, lines) => 60.0 * f64::from(lines),
            MouseScrollDelta::PixelDelta(pixel) => {
                pixel.y / self.display.as_ref()?.window.scale_factor()
            }
        };
        if !delta.is_finite() {
            return None;
        }
        let scroll =
            self.runtime
                .scroll_native(map, x, y, -delta.round().clamp(-2048.0, 2048.0) as i32)?;
        self.world.scroll_action(scroll)
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.draw() {
            self.failure = Some(error);
            event_loop.exit();
        }
    }
}

impl<W: DesktopWorld> ApplicationHandler for Desktop<W> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.display.is_none() {
            match self.create_display(event_loop) {
                Ok(()) => self.redraw(event_loop),
                Err(error) => {
                    self.failure = Some(error);
                    event_loop.exit();
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(interval) = self.world.poll_interval() else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };
        let now = Instant::now();
        if now >= self.next_poll {
            self.next_poll = now + interval.max(std::time::Duration::from_millis(16));
            if self.world.poll() {
                self.redraw(event_loop);
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_poll));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self
            .display
            .as_ref()
            .is_none_or(|display| display.window.id() != id)
        {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.pressed_target = None;
                self.redraw(event_loop);
            }
            WindowEvent::Focused(focused) => {
                self.pressed_target = None;
                self.focused = focused;
                self.composing = false;
                self.redraw(event_loop);
            }
            WindowEvent::CursorMoved { position, .. } => self.pointer = Some(position),
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                self.pressed_target = None;
            }
            WindowEvent::MouseWheel { delta, .. } if self.focused => {
                if let Some(action) = self.wheel_action(delta) {
                    self.apply(event_loop, vec![action]);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.focused => {
                let target = self.pointer_position().zip(self.presented.as_ref());
                if state == ElementState::Pressed {
                    self.pressed_target = target.and_then(|((x, y), map)| {
                        map.target_at(x, y).cloned().map(|key| (map.id(), key))
                    });
                } else if let (Some((frame, key)), Some(((x, y), map))) =
                    (self.pressed_target.take(), target)
                {
                    if frame == map.id() && map.target_at(x, y) == Some(&key) {
                        let outcome = self.runtime.activate_native(map, x, y);
                        if outcome.consumed || !outcome.actions.is_empty() {
                            self.apply(event_loop, outcome.actions);
                        }
                    }
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed
                && !self.composing
                && self.focused
                && self.presented.is_some() =>
            {
                if let Some(translated) = translate_key(event.logical_key, self.modifiers) {
                    if self.activation_repeats.allow(&translated, event.repeat) {
                        self.keyboard(event_loop, translated);
                    }
                }
            }
            WindowEvent::Ime(Ime::Preedit(text, _)) => self.composing = !text.is_empty(),
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.composing = false;
                if text.len() <= 1024 {
                    self.keyboard(event_loop, Event::Paste(text));
                }
            }
            WindowEvent::Ime(Ime::Disabled) => self.composing = false,
            _ => {}
        }
    }
}

#[derive(Default)]
struct ActivationRepeats {
    enter_blocked: bool,
    space_blocked: bool,
}

impl ActivationRepeats {
    fn block(&mut self) {
        self.enter_blocked = true;
        self.space_blocked = true;
    }

    fn allow(&mut self, event: &Event, repeat: bool) -> bool {
        let Event::Key(key) = event else {
            return true;
        };
        let blocked = match key.code {
            KeyCode::Enter => &mut self.enter_blocked,
            KeyCode::Char(' ') => &mut self.space_blocked,
            _ => return true,
        };
        if !repeat {
            *blocked = false;
        }
        !*blocked
    }
}

fn resolve_focus<'runtime, A: Clone>(
    runtime: &'runtime mut UiRuntime<A>,
    map: &NativeHitMap,
    window_focused: bool,
    requested: Option<TargetKey>,
    repeats: &mut ActivationRepeats,
) -> Option<&'runtime TargetKey> {
    if !window_focused {
        return None;
    }
    if let Some(key) = requested {
        if runtime.focus() != Some(&key) && runtime.set_native_focus(map, &key) {
            // A held key belongs to the old focus and cannot activate this control.
            repeats.block();
        }
    }
    runtime.focus()
}

fn translate_key(key: Key, state: ModifiersState) -> Option<Event> {
    let mut modifiers = KeyModifiers::empty();
    modifiers.set(KeyModifiers::SHIFT, state.shift_key());
    modifiers.set(KeyModifiers::CONTROL, state.control_key());
    modifiers.set(KeyModifiers::ALT, state.alt_key());
    if state.super_key() {
        return None;
    }
    let code = match key {
        Key::Named(NamedKey::Tab) => KeyCode::Tab,
        Key::Named(NamedKey::Enter) => KeyCode::Enter,
        Key::Named(NamedKey::Escape) => KeyCode::Esc,
        Key::Named(NamedKey::Backspace) => KeyCode::Backspace,
        Key::Named(NamedKey::Delete) => KeyCode::Delete,
        Key::Named(NamedKey::ArrowLeft) => KeyCode::Left,
        Key::Named(NamedKey::ArrowRight) => KeyCode::Right,
        Key::Named(NamedKey::ArrowUp) => KeyCode::Up,
        Key::Named(NamedKey::ArrowDown) => KeyCode::Down,
        Key::Named(NamedKey::Home) => KeyCode::Home,
        Key::Named(NamedKey::End) => KeyCode::End,
        Key::Named(NamedKey::PageUp) => KeyCode::PageUp,
        Key::Named(NamedKey::PageDown) => KeyCode::PageDown,
        Key::Named(NamedKey::Space) => KeyCode::Char(' '),
        Key::Character(text) => {
            let mut chars = text.chars();
            let first = chars.next()?;
            if chars.next().is_some() && !state.control_key() && !state.alt_key() {
                return Some(Event::Paste(text.to_string()));
            }
            KeyCode::Char(first)
        }
        _ => return None,
    };
    Some(Event::Key(KeyEvent::new(code, modifiers)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gibson::ui::native::{LogicalRect, NativeScene, PaintedTarget};
    use gibson::ui::{button, column, modal, Element};
    use std::time::Duration;

    fn frame<'a>(runtime: &mut UiRuntime<u8>, tree: &'a Element<u8>) -> NativeScene<'a> {
        runtime
            .native_frame(
                tree,
                UiEnvironment::default(),
                Duration::ZERO,
                NativeFrameId {
                    view: 1,
                    revision: 1,
                },
            )
            .unwrap()
    }

    fn target(key: &str, x: i32) -> PaintedTarget {
        let bounds = LogicalRect {
            x,
            y: 0,
            width: 30,
            height: 24,
        };
        PaintedTarget {
            key: TargetKey::named(key),
            bounds,
            clip: bounds,
        }
    }

    #[test]
    fn focus_request_drops_on_blur_and_does_not_activate() {
        let tree = column().children([
            button("First").key("first").on_press(1),
            button("Destination").key("destination").on_press(2),
        ]);
        let mut runtime = UiRuntime::new(skins::BLACK_ICE);
        let scene = frame(&mut runtime, &tree);
        let map =
            NativeHitMap::new(&scene, &[target("first", 0), target("destination", 40)]).unwrap();
        let first = TargetKey::named("first");
        let destination = TargetKey::named("destination");
        let enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()));
        let ctrl_enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));
        let space = Event::Key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::empty()));
        let backspace = Event::Key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::empty()));
        let mut repeats = ActivationRepeats::default();

        let mut request = Some(destination.clone());
        assert_eq!(
            resolve_focus(&mut runtime, &map, false, request.take(), &mut repeats),
            None
        );
        assert_eq!(runtime.focus(), Some(&first));
        assert_eq!(
            resolve_focus(&mut runtime, &map, true, request.take(), &mut repeats),
            Some(&first)
        );
        resolve_focus(&mut runtime, &map, true, Some(first.clone()), &mut repeats);
        assert!(repeats.allow(&enter, true));
        assert!(repeats.allow(&space, true));
        assert_eq!(
            resolve_focus(
                &mut runtime,
                &map,
                true,
                Some(destination.clone()),
                &mut repeats
            ),
            Some(&destination)
        );
        assert!(!repeats.allow(&enter, true));
        assert!(!repeats.allow(&ctrl_enter, true));
        assert!(!repeats.allow(&space, true));
        assert!(repeats.allow(&backspace, true));

        // A fresh Enter is accepted. It does not release the separate Space guard.
        assert!(repeats.allow(&enter, false));
        assert!(repeats.allow(&enter, true));
        assert!(!repeats.allow(&space, true));
        assert!(repeats.allow(&space, false));
        assert_eq!(runtime.handle_native_event(&map, &enter).actions, vec![2]);
        assert!(runtime.handle_native_event(&map, &enter).actions.is_empty());
    }

    #[test]
    fn focus_request_refuses_nonpainted_disabled_and_stale_controls() {
        let tree = column().children([
            button("First").key("first").on_press(1),
            button("Skipped by painter").key("hidden").on_press(2),
            button("Disabled")
                .key("disabled")
                .disabled(true)
                .on_press(3),
        ]);
        let mut runtime = UiRuntime::new(skins::BLACK_ICE);
        let old_scene = frame(&mut runtime, &tree);
        let old_map =
            NativeHitMap::new(&old_scene, &[target("first", 0), target("hidden", 40)]).unwrap();
        let scene = frame(&mut runtime, &tree);
        let mut clipped = target("hidden", 40);
        clipped.clip.width = 0;
        let map = NativeHitMap::new(
            &scene,
            &[target("first", 0), clipped, target("disabled", 80)],
        )
        .unwrap();
        let first = TargetKey::named("first");
        let hidden = TargetKey::named("hidden");
        let disabled = TargetKey::named("disabled");

        // The old map had painted the same key and uses the same numeric frame ID.
        assert_eq!(old_map.id(), map.id());
        assert!(old_map.is_visible(&hidden));
        assert!(!runtime.set_native_focus(&old_map, &hidden));
        // Semantic eligibility alone would admit this target.
        assert!(runtime.set_focus(&hidden));
        assert!(runtime.set_focus(&first));
        assert!(!runtime.set_native_focus(&map, &hidden));
        // Incorrectly reported geometry must not make a disabled control eligible.
        assert!(map.is_visible(&disabled));
        assert!(!runtime.set_native_focus(&map, &disabled));
        assert_eq!(runtime.focus(), Some(&first));
    }

    #[test]
    fn focus_request_cannot_leave_the_active_modal() {
        let tree = column()
            .child(button("Underlay").key("underlay").on_press(1))
            .overlay(modal("Foreground").key("foreground").children([
                button("First").key("first").on_press(2),
                button("Second").key("second").on_press(3),
            ]));
        let mut runtime = UiRuntime::new(skins::BLACK_ICE);
        let scene = frame(&mut runtime, &tree);
        let map = NativeHitMap::new(
            &scene,
            &[
                target("underlay", 0),
                target("first", 40),
                target("second", 80),
            ],
        )
        .unwrap();
        let underlay = TargetKey::named("underlay");
        let first = TargetKey::named("first");
        let second = TargetKey::named("second");
        let enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()));
        let mut repeats = ActivationRepeats::default();

        // A renderer may report background geometry. The runtime still owns scope.
        assert!(map.is_visible(&underlay));
        assert_eq!(
            resolve_focus(&mut runtime, &map, true, Some(underlay), &mut repeats),
            Some(&first)
        );
        assert!(repeats.allow(&enter, true));
        assert_eq!(
            resolve_focus(&mut runtime, &map, true, Some(second.clone()), &mut repeats),
            Some(&second)
        );
        assert!(!repeats.allow(&enter, true));
    }
}
