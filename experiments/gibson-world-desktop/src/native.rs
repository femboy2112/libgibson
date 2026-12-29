mod paint;

use self::paint::{paint, Canvas, Typography};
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
use winit::event::{ElementState, Ime, MouseButton, WindowEvent};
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
    typography: Typography,
    display: Option<Display>,
    presented: Option<NativeHitMap>,
    pointer: Option<PhysicalPosition<f64>>,
    pressed_target: Option<(NativeFrameId, TargetKey)>,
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
            typography: Typography::new(),
            display: None,
            presented: None,
            pointer: None,
            pressed_target: None,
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
        let Some(display) = self.display.as_mut() else {
            return Ok(());
        };
        let size = display.window.inner_size();
        let (Some(pixel_width), Some(pixel_height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        if u64::from(size.width) * u64::from(size.height) > 12_000_000 {
            return Err(
                "window exceeds the desktop fixture's 12 megapixel allocation budget".into(),
            );
        }
        let scale = display.window.scale_factor();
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
        let mut canvas = Canvas::new(
            &mut buffer,
            size.width,
            size.height,
            scale,
            &mut self.typography,
        );
        let targets = paint(
            &mut canvas,
            &scene,
            width,
            height,
            self.runtime.focus().filter(|_| self.focused),
            self.world.high_contrast(),
        );
        let presented = NativeHitMap::new(&scene, &targets)?;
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
        let outcome = self.runtime.handle_native_event(map, &event);
        if outcome.consumed || !outcome.actions.is_empty() {
            self.apply(event_loop, outcome.actions);
        }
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
            } if event.state == ElementState::Pressed && !self.composing => {
                if let Some(event) = translate_key(event.logical_key, self.modifiers) {
                    self.keyboard(event_loop, event);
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
