use crate::software::{validate_dimensions, Framebuffer, SoftwareRenderer};
use crate::{DesktopWorld, Wake, WindowSpec, WindowViewport};
use gibson::input::{Event, KeyCode, KeyEvent, KeyModifiers};
use gibson::ui::native::{NativeFrameId, NativeHitMap};
use gibson::ui::prelude::EventOutcome;
use gibson::ui::{skins, Control, Key as TargetKey, MotionPreference, UiEnvironment, UiRuntime};
use std::collections::HashMap;
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Ime, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

pub fn run<W: DesktopWorld + 'static>(mut world: W) -> Result<W, Box<dyn Error>> {
    let event_loop = EventLoop::<()>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let pending = Arc::new(AtomicBool::new(false));
    let producer = pending.clone();
    world.connect_wake(Wake(Arc::new(move || {
        if !producer.swap(true, Ordering::AcqRel) {
            let _ = proxy.send_event(());
        }
    })));
    let mut app = Desktop {
        world,
        renderer: SoftwareRenderer::default(),
        views: HashMap::new(),
        started: Instant::now(),
        next_poll: Instant::now(),
        pending,
        initialized: false,
        failure: None,
    };
    event_loop.run_app(&mut app)?;
    match app.failure {
        Some(error) => Err(error),
        None => Ok(app.world),
    }
}

struct Desktop<W: DesktopWorld> {
    world: W,
    renderer: SoftwareRenderer,
    views: HashMap<WindowId, View<W::Action>>,
    started: Instant,
    next_poll: Instant,
    pending: Arc<AtomicBool>,
    initialized: bool,
    failure: Option<Box<dyn Error>>,
}

struct View<A> {
    id: u64,
    revision: u64,
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    runtime: UiRuntime<A>,
    presented: Option<NativeHitMap>,
    pointer: Option<PhysicalPosition<f64>>,
    pressed: Option<Press>,
    modifiers: ModifiersState,
    composing: bool,
    focused: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pointer {
    Mouse,
    Touch(u64),
}

struct Press {
    pointer: Pointer,
    frame: NativeFrameId,
    key: TargetKey,
}

impl<A: Clone + 'static> View<A> {
    fn new(
        event_loop: &ActiveEventLoop,
        id: u64,
        spec: WindowSpec,
    ) -> Result<Self, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title(spec.title)
            .with_inner_size(LogicalSize::new(spec.width, spec.height))
            .with_min_inner_size(LogicalSize::new(320, 200));
        let window = Rc::new(event_loop.create_window(attributes)?);
        window.set_ime_allowed(true);
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        Ok(Self {
            id,
            revision: 0,
            window,
            surface,
            runtime: UiRuntime::new(skins::BLACK_ICE),
            presented: None,
            pointer: None,
            pressed: None,
            modifiers: ModifiersState::empty(),
            composing: false,
            focused: false,
        })
    }

    fn invalidate(&mut self) {
        self.presented = None;
        self.pressed = None;
        self.runtime.invalidate_native_frame();
    }

    fn draw(
        &mut self,
        world: &impl DesktopWorld<Action = A>,
        renderer: &mut SoftwareRenderer,
        time: Duration,
    ) -> Result<(), Box<dyn Error>> {
        self.invalidate();
        let size = self.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        let scale = self.window.scale_factor();
        validate_dimensions(size.width, size.height, scale)?;
        let tree = world.tree_for_window(
            self.id,
            WindowViewport {
                width: (f64::from(size.width) / scale).floor() as u32,
                height: (f64::from(size.height) / scale).floor() as u32,
                scale,
            },
        );
        let environment = UiEnvironment {
            motion: MotionPreference::None,
            ..UiEnvironment::default()
        };
        let revision = self
            .revision
            .checked_add(1)
            .ok_or("window revision exhausted")?;
        let id = NativeFrameId {
            view: self.id,
            revision,
        };
        let scene = self.runtime.native_frame(&tree, environment, time, id)?;
        self.surface.resize(width, height)?;
        let mut buffer = self.surface.buffer_mut()?;
        let map = renderer.render(
            Framebuffer {
                pixels: &mut buffer,
                width: size.width,
                height: size.height,
                scale,
            },
            &scene,
            self.runtime.focus().filter(|_| self.focused),
            world.palette(),
        )?;
        self.window.pre_present_notify();
        buffer.present()?;
        self.revision = revision;
        self.presented = Some(map);
        Ok(())
    }

    fn position(&self, physical: PhysicalPosition<f64>) -> (i32, i32) {
        let scale = self.window.scale_factor();
        (
            (physical.x / scale).floor() as i32,
            (physical.y / scale).floor() as i32,
        )
    }

    fn begin_press(&mut self, pointer: Pointer, physical: PhysicalPosition<f64>) {
        if self.pressed.is_some() {
            return;
        }
        let (x, y) = self.position(physical);
        self.pressed = self.presented.as_ref().and_then(|map| {
            map.target_at(x, y).cloned().map(|key| Press {
                pointer,
                frame: map.id(),
                key,
            })
        });
    }

    fn end_press(&mut self, pointer: Pointer, physical: PhysicalPosition<f64>) -> EventOutcome<A> {
        if self
            .pressed
            .as_ref()
            .is_none_or(|press| press.pointer != pointer)
        {
            return EventOutcome::default();
        }
        let press = self.pressed.take().expect("checked press source");
        let (x, y) = self.position(physical);
        match self.presented.as_ref() {
            Some(map) if press.frame == map.id() && map.target_at(x, y) == Some(&press.key) => {
                self.runtime.activate_native(map, x, y)
            }
            _ => EventOutcome::default(),
        }
    }

    fn cancel_press(&mut self, pointer: Pointer) {
        if self
            .pressed
            .as_ref()
            .is_some_and(|press| press.pointer == pointer)
        {
            self.pressed = None;
        }
    }

    fn keyboard(&mut self, event: Event) -> EventOutcome<A> {
        match self.presented.as_ref().filter(|_| self.focused) {
            Some(map) => self.runtime.handle_native_event(map, &event),
            None => EventOutcome::default(),
        }
    }

    fn input(&mut self, event: WindowEvent) -> EventOutcome<A> {
        match event {
            WindowEvent::CursorMoved { position, .. } => self.pointer = Some(position),
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                self.cancel_press(Pointer::Mouse);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.focused => {
                if let Some(position) = self.pointer {
                    if state == ElementState::Pressed {
                        self.begin_press(Pointer::Mouse, position);
                    } else {
                        return self.end_press(Pointer::Mouse, position);
                    }
                }
            }
            WindowEvent::Touch(touch) if self.focused => {
                let pointer = Pointer::Touch(touch.id);
                match touch.phase {
                    TouchPhase::Started => self.begin_press(pointer, touch.location),
                    TouchPhase::Ended => return self.end_press(pointer, touch.location),
                    TouchPhase::Cancelled => self.cancel_press(pointer),
                    TouchPhase::Moved => {}
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed && !self.composing => {
                if let Some(event) = translate_key(event.logical_key, self.modifiers) {
                    return self.keyboard(event);
                }
            }
            WindowEvent::Ime(Ime::Preedit(text, _)) => self.composing = !text.is_empty(),
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.composing = false;
                if text.len() <= 1024 {
                    return self.keyboard(Event::Paste(text));
                }
            }
            WindowEvent::Ime(Ime::Disabled) => self.composing = false,
            _ => {}
        }
        EventOutcome::default()
    }
}

impl<W: DesktopWorld> Desktop<W> {
    fn draw(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        let Some(view) = self.views.get_mut(&id) else {
            return;
        };
        if let Err(error) = view.draw(&self.world, &mut self.renderer, self.started.elapsed()) {
            self.failure = Some(error);
            event_loop.exit();
        }
    }

    fn invalidate_others(&mut self, origin: Option<WindowId>) {
        for (&window, view) in &mut self.views {
            if Some(window) != origin {
                view.invalidate();
                view.window.request_redraw();
            }
        }
    }

    fn create_windows(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let specs = self.world.initial_windows();
        if specs.is_empty() || specs.len() > 8 {
            return Err("desktop world must open between one and eight windows".into());
        }
        for (index, spec) in specs.into_iter().enumerate() {
            let view = View::new(event_loop, index as u64 + 1, spec)?;
            view.window.request_redraw();
            self.views.insert(view.window.id(), view);
        }
        Ok(())
    }
}

impl<W: DesktopWorld> ApplicationHandler<()> for Desktop<W> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.initialized {
            self.initialized = true;
            if let Err(error) = self.create_windows(event_loop) {
                self.failure = Some(error);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, (): ()) {
        self.pending.store(false, Ordering::Release);
        if self.world.poll() {
            self.invalidate_others(None);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(interval) = self.world.poll_interval() else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };
        let now = Instant::now();
        if now >= self.next_poll {
            self.next_poll = now + interval.max(Duration::from_millis(16));
            if self.world.poll() {
                self.invalidate_others(None);
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_poll));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(view) = self.views.get_mut(&id) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                self.views.remove(&id);
                if self.views.is_empty() {
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => self.draw(event_loop, id),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                view.invalidate();
                view.window.request_redraw();
            }
            WindowEvent::Focused(focused) => {
                view.focused = focused;
                view.composing = false;
                view.modifiers = ModifiersState::empty();
                view.invalidate();
                if focused {
                    // Key events can follow Focused before the next redraw.
                    self.draw(event_loop, id);
                } else {
                    view.window.request_redraw();
                }
            }
            event => {
                let outcome = view.input(event);
                if outcome.consumed || !outcome.actions.is_empty() {
                    let changed = !outcome.actions.is_empty();
                    for action in outcome.actions {
                        if self.world.apply_from_window(view.id, action) == Control::Quit {
                            event_loop.exit();
                            return;
                        }
                    }
                    if changed {
                        self.invalidate_others(Some(id));
                    }
                    self.draw(event_loop, id);
                }
            }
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
