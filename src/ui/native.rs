//! Experimental, renderer-neutral semantic projection before terminal lowering.
//!
//! A backend lays out these descriptors in its own logical units and reports
//! the geometry it painted. Sources retain their original straight-alpha
//! pixels. This module owns neither a window nor the application's actions.

use super::compile::{key, UiMetadata, MAX_UI_ELEMENTS};
use super::element::{area_cols, Element, ElementKind, Key, ToneSpan};
use super::interaction::UiError;
use super::style::{ControlAppearance, Emphasis, Tone};
use crate::cell::Line;
use crate::node::{FitIntent, ImageKey};
use crate::raster::{over_pixel, RgbRaster, RgbaRaster};
use crate::{TextAreaState, TextInputState};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub mod layout;
mod viewport;
use viewport::NativeViewportRegion;
pub use viewport::{NativeViewport, NativeViewportPosition, NativeViewportScroll};

static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);

/// A host's view identity and presentation revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeFrameId {
    pub view: u64,
    pub revision: u64,
}

/// Backend layout coordinates, independent of physical pixels and cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogicalRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl LogicalRect {
    fn contains(self, x: i32, y: i32) -> bool {
        let dx = i64::from(x) - i64::from(self.x);
        let dy = i64::from(y) - i64::from(self.y);
        (0..i64::from(self.width)).contains(&dx) && (0..i64::from(self.height)).contains(&dy)
    }

    fn overlaps(self, clip: Self) -> bool {
        let left = i64::from(self.x.max(clip.x));
        let top = i64::from(self.y.max(clip.y));
        let right = (i64::from(self.x) + i64::from(self.width))
            .min(i64::from(clip.x) + i64::from(clip.width));
        let bottom = (i64::from(self.y) + i64::from(self.height))
            .min(i64::from(clip.y) + i64::from(clip.height));
        left < right && top < bottom
    }
}

/// Coordinates in an actual pixel grid. Source pixels and destination pixels
/// have a one-to-one mapping in the reference compositor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramebufferRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Semantic layout hints. Integer hints come from the existing cell-oriented
/// builders. A native backend may translate those hints and measure with its
/// own shaped fonts. They are not painted cell positions.
#[derive(Debug, Clone, Copy)]
pub struct NativeLayout {
    pub width_columns: Option<u16>,
    pub height_rows: Option<u16>,
    pub percent_width: Option<f32>,
    pub percent_height: Option<f32>,
    pub grow: Option<f32>,
    pub gap_cells: Option<u16>,
    pub padding_cells: Option<u16>,
    pub breakpoint_columns: Option<u16>,
}

/// The descriptors currently available to a native backend.
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum NativeKind<'a> {
    Screen,
    Row,
    Column,
    Stack,
    Spacer,
    Text(&'a str),
    Heading(&'a str),
    Code(&'a str),
    RichLabel(&'a Line),
    TonedLabel(&'a [ToneSpan]),
    Button(&'a str),
    Choice(&'a str),
    Toggle(&'a str),
    Input(&'a TextInputState, Option<&'a str>),
    /// App-owned multiline draft, wrap columns and visible editor rows.
    TextArea(&'a TextAreaState, u16, u16),
    Status(&'a str),
    Image(&'a RgbaRaster, FitIntent),
    Modal(&'a str),
    Panel(&'a str),
    Viewport {
        column: i32,
        row: i32,
        native: Option<&'a NativeViewportPosition>,
    },
    Divider,
    /// The native subset has no faithful descriptor for this element.
    /// The backend can expose a labelled omission, with the terminal path
    /// available to hosts that need the original content.
    CellFallback(&'a str),
}

/// One semantic element. A view paints children in layout order and overlays
/// above them. Only declared eligible targets can be included in its hit map.
#[non_exhaustive]
pub struct NativeNode<'a> {
    pub key: Option<Key>,
    pub kind: NativeKind<'a>,
    pub layout: NativeLayout,
    pub disabled: bool,
    pub selected: bool,
    pub is_target: bool,
    pub tone: Tone,
    pub emphasis: Emphasis,
    pub control_appearance: ControlAppearance,
    pub image_key: Option<ImageKey>,
    pub error: Option<&'a str>,
    pub hint: Option<&'a str>,
    pub children: Vec<Self>,
    pub overlays: Vec<Self>,
    scroll_eligible: bool,
}

/// One validated tree at the caller's explicit presentation time.
#[non_exhaustive]
pub struct NativeScene<'a> {
    pub root: NativeNode<'a>,
    pub id: NativeFrameId,
    pub time: Duration,
    pub focus: Option<Key>,
    stamp: u64,
    targets: BTreeSet<Key>,
}

impl<'a> NativeScene<'a> {
    pub(super) fn build<A>(
        element: &'a Element<A>,
        metadata: &UiMetadata<A>,
        id: NativeFrameId,
        time: Duration,
    ) -> Result<Self, UiError> {
        let active_modal = metadata.interactions.active_modal().map(|modal| &modal.key);
        let mut projection = Projection {
            metadata,
            targets: BTreeSet::new(),
            remaining: MAX_UI_ELEMENTS,
            active_modal,
        };
        let root = projection.node(element, &mut Vec::new(), false, active_modal.is_none())?;
        Ok(Self {
            root,
            id,
            time,
            focus: None,
            stamp: NEXT_STAMP.fetch_add(1, Ordering::Relaxed),
            targets: projection.targets,
        })
    }

    pub(super) fn stamp(&self) -> u64 {
        self.stamp
    }

    pub(super) fn supports(&self, target: &Key) -> bool {
        self.targets.contains(target)
    }
}

struct Projection<'m, A> {
    metadata: &'m UiMetadata<A>,
    targets: BTreeSet<Key>,
    remaining: usize,
    active_modal: Option<&'m Key>,
}

impl<A> Projection<'_, A> {
    fn node<'a>(
        &mut self,
        element: &'a Element<A>,
        path: &mut Vec<usize>,
        inert: bool,
        active_scope: bool,
    ) -> Result<NativeNode<'a>, UiError> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or(UiError::TooManyElements {
                limit: MAX_UI_ELEMENTS,
            })?;

        let kind = content(element);
        let key = (!inert).then(|| key(element, path));
        let active_scope = if matches!(kind, NativeKind::Modal(_)) {
            key.as_ref() == self.active_modal
        } else {
            active_scope
        };
        let disabled = inert
            || key
                .as_ref()
                .and_then(|key| self.metadata.keys.get(key))
                .is_some_and(|state| state.disabled);
        let is_target = !matches!(kind, NativeKind::CellFallback(_))
            && key
                .as_ref()
                .is_some_and(|key| self.metadata.tags.contains_key(key));
        if is_target {
            self.targets.extend(key.iter().cloned());
        }

        let mut children = Vec::new();
        let inert_children = inert || matches!(element.kind, ElementKind::ToastLane);
        for (index, child) in element.children.iter().enumerate() {
            path.push(index);
            children.push(self.node(child, path, inert_children, active_scope)?);
            path.pop();
        }
        let mut overlays = Vec::new();
        for (index, child) in element.overlays.iter().enumerate() {
            path.extend([usize::MAX, index]);
            overlays.push(self.node(child, path, inert, active_scope)?);
            path.truncate(path.len() - 2);
        }
        let layout = &element.layout;
        Ok(NativeNode {
            key,
            kind,
            layout: NativeLayout {
                width_columns: layout.width,
                height_rows: layout.height,
                percent_width: layout.percent_width,
                percent_height: layout.percent_height,
                grow: layout.grow,
                gap_cells: layout.gap,
                padding_cells: layout.padding,
                breakpoint_columns: layout.breakpoint,
            },
            disabled,
            selected: element.selected,
            is_target,
            tone: element.tone,
            emphasis: element.emphasis,
            control_appearance: element.control_appearance,
            image_key: element.image_key,
            error: element.error.as_deref(),
            hint: element.hint.as_deref(),
            children,
            overlays,
            scroll_eligible: active_scope && !disabled,
        })
    }
}

fn content<A>(element: &Element<A>) -> NativeKind<'_> {
    match &element.kind {
        ElementKind::Screen => NativeKind::Screen,
        ElementKind::Row | ElementKind::Tabs => NativeKind::Row,
        ElementKind::Column | ElementKind::List | ElementKind::ToastLane => NativeKind::Column,
        ElementKind::Stack => NativeKind::Stack,
        ElementKind::Spacer => NativeKind::Spacer,
        ElementKind::Text(text) | ElementKind::Label(text) => NativeKind::Text(text),
        ElementKind::Heading(text) => NativeKind::Heading(text),
        ElementKind::Code(text) => NativeKind::Code(text),
        ElementKind::RichLabel(line) => NativeKind::RichLabel(line),
        ElementKind::TonedLabel(spans) => NativeKind::TonedLabel(spans),
        ElementKind::Button(label) => NativeKind::Button(label),
        ElementKind::Choice(label) => NativeKind::Choice(label),
        ElementKind::Toggle(label) => NativeKind::Toggle(label),
        ElementKind::Input { state, placeholder } => {
            NativeKind::Input(state, placeholder.as_deref())
        }
        ElementKind::Area { state, rows } => NativeKind::TextArea(state, area_cols(element), *rows),
        ElementKind::Status(text) | ElementKind::Badge(text) | ElementKind::Toast(text) => {
            NativeKind::Status(text)
        }
        ElementKind::Image { alt, .. } => match element.source.as_deref() {
            Some(source) => NativeKind::Image(source, element.image_fit),
            None if alt.is_empty() => NativeKind::CellFallback("Cell image"),
            None => NativeKind::CellFallback(alt),
        },
        ElementKind::Modal(title) => NativeKind::Modal(title),
        ElementKind::Panel(title)
        | ElementKind::Card(title)
        | ElementKind::Section(title)
        | ElementKind::FormRow(title) => NativeKind::Panel(title),
        ElementKind::Viewport(column, row, native) => NativeKind::Viewport {
            column: *column,
            row: *row,
            native: native.as_ref(),
        },
        ElementKind::Divider => NativeKind::Divider,
        ElementKind::Progress { label, .. } | ElementKind::ProgressSteps { label, .. } => {
            NativeKind::CellFallback(label)
        }
        ElementKind::Sparkline(_) => NativeKind::CellFallback("Cell sparkline"),
        ElementKind::Table { .. } => NativeKind::CellFallback("Cell table"),
        ElementKind::Raw(_) | ElementKind::Presented(_) => NativeKind::CellFallback("Cell content"),
    }
}

/// An eligible target and its final clip in logical coordinates. Report targets
/// in actual back-to-front paint order, after transforms, viewport clipping and
/// layout. Omit targets skipped by the painter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaintedTarget {
    pub key: Key,
    pub bounds: LogicalRect,
    pub clip: LogicalRect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum NativeHitError {
    TooManyTargets,
    UnknownTarget(Key),
    DuplicateTarget(Key),
}

impl fmt::Display for NativeHitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyTargets => f.write_str("too many painted targets for native frame"),
            Self::UnknownTarget(key) => write!(f, "unknown native target: {key}"),
            Self::DuplicateTarget(key) => write!(f, "duplicate native target: {key}"),
        }
    }
}

impl std::error::Error for NativeHitError {}

/// Hit geometry committed by a renderer for one exact scene.
pub struct NativeHitMap {
    id: NativeFrameId,
    stamp: u64,
    regions: Vec<PaintedTarget>,
    visibility: BTreeMap<Key, bool>,
    viewports: Vec<NativeViewportRegion>,
}

impl NativeHitMap {
    pub fn new(scene: &NativeScene<'_>, regions: &[PaintedTarget]) -> Result<Self, NativeHitError> {
        Self::with_viewports(scene, regions, Vec::new())
    }

    fn with_viewports(
        scene: &NativeScene<'_>,
        regions: &[PaintedTarget],
        viewports: Vec<NativeViewportRegion>,
    ) -> Result<Self, NativeHitError> {
        if regions.len() > MAX_UI_ELEMENTS {
            return Err(NativeHitError::TooManyTargets);
        }
        let mut visibility = BTreeMap::new();
        for region in regions {
            if !scene.supports(&region.key) {
                return Err(NativeHitError::UnknownTarget(region.key.clone()));
            }
            if visibility
                .insert(region.key.clone(), region.bounds.overlaps(region.clip))
                .is_some()
            {
                return Err(NativeHitError::DuplicateTarget(region.key.clone()));
            }
        }
        Ok(Self {
            id: scene.id,
            stamp: scene.stamp,
            regions: regions.to_vec(),
            visibility,
            viewports,
        })
    }

    pub fn id(&self) -> NativeFrameId {
        self.id
    }

    pub(super) fn stamp(&self) -> u64 {
        self.stamp
    }

    /// Whether the target has a nonempty painted rectangle inside its clip.
    pub fn is_visible(&self, key: &Key) -> bool {
        self.visibility.get(key).copied().unwrap_or(false)
    }

    /// The frontmost painted target containing this point. Eligibility and
    /// modal capture are applied by the runtime at activation time.
    pub fn target_at(&self, x: i32, y: i32) -> Option<&Key> {
        self.regions
            .iter()
            .rev()
            .find(|target| target.bounds.contains(x, y) && target.clip.contains(x, y))
            .map(|target| &target.key)
    }

    pub(super) fn scroll_at(&self, x: i32, y: i32, delta: i32) -> Option<NativeViewportScroll> {
        self.viewports
            .iter()
            .rev()
            .find(|region| region.clip.contains(x, y))?
            .scroll(delta)
    }

    pub(super) fn page(&self, key: &Key, down: bool) -> Option<NativeViewportScroll> {
        self.viewports
            .iter()
            .find(|region| &region.key == key)?
            .page(down)
    }
}

/// Paint an original source at natural pixel resolution into an opaque,
/// bounded framebuffer. Uses the same straight-alpha blend as
/// [`crate::raster::composite_over`] and allocates no intermediate raster.
/// This is the reference path for source detail, ordering and clipping.
pub fn composite_source(
    framebuffer: &mut RgbRaster,
    source: &RgbaRaster,
    offset: (i32, i32),
    clip: FramebufferRect,
) {
    let (left, top) = (i64::from(offset.0), i64::from(offset.1));
    let (clip_x, clip_y) = (i64::from(clip.x), i64::from(clip.y));
    let x_start = left.max(clip_x).max(0);
    let y_start = top.max(clip_y).max(0);
    let x_end = (left + i64::from(source.width()))
        .min(clip_x + i64::from(clip.width))
        .min(i64::from(framebuffer.width()));
    let y_end = (top + i64::from(source.height()))
        .min(clip_y + i64::from(clip.height))
        .min(i64::from(framebuffer.height()));
    if x_start >= x_end || y_start >= y_end {
        return;
    }

    let stride = usize::from(framebuffer.width());
    let source_stride = usize::from(source.width());
    let destination = framebuffer.pixels_mut();
    for y in y_start..y_end {
        let row = y as usize * stride;
        let source_row = (y - top) as usize * source_stride;
        for x in x_start..x_end {
            let index = row + x as usize;
            let color = source.pixels()[source_row + (x - left) as usize];
            destination[index] = over_pixel(destination[index], color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::downscale_area;
    use crate::ui::{
        button, modal, pixel_image, raw, screen, skins, text, UiEnvironment, UiRuntime,
    };
    use crate::{Event, KeyCode, KeyEvent, KeyModifiers, Node};
    use std::sync::Arc;

    fn environment() -> UiEnvironment {
        UiEnvironment {
            width: 80,
            height: 24,
            ..UiEnvironment::default()
        }
    }

    fn frame_id(revision: u64) -> NativeFrameId {
        NativeFrameId { view: 3, revision }
    }

    fn rect(x: i32, y: i32, width: u32, height: u32) -> LogicalRect {
        LogicalRect {
            x,
            y,
            width,
            height,
        }
    }

    fn target(key: &str, bounds: LogicalRect, clip: LogicalRect) -> PaintedTarget {
        PaintedTarget {
            key: Key::named(key),
            bounds,
            clip,
        }
    }

    #[test]
    fn source_and_unicode_stay_in_native_scene_before_cell_lowering() {
        let source = Arc::new(
            RgbaRaster::from_pixels(
                5,
                3,
                (0..15)
                    .map(|index| [index * 13, index * 5, 255 - index * 7, index * 17])
                    .collect(),
            )
            .unwrap(),
        );
        let sample = "字 café e\u{301} עברית";
        let world = screen::<()>()
            .child(pixel_image(Arc::clone(&source), (1, 1)).key("image"))
            .child(text(sample))
            .child(raw(Node::col()).key("legacy"));
        let mut runtime = UiRuntime::new(skins::SWISS_SIGNAL);
        let scene = runtime
            .native_frame(
                &world,
                environment(),
                Duration::from_millis(32),
                frame_id(1),
            )
            .unwrap();
        let NativeKind::Image(projected_source, FitIntent::Contain) = scene.root.children[0].kind
        else {
            panic!("missing source raster");
        };
        assert!(std::ptr::eq(projected_source, source.as_ref()));
        assert_eq!(
            (projected_source.width(), projected_source.height()),
            (5, 3)
        );
        assert_eq!(projected_source.pixels()[0], [0, 0, 255, 0]);
        assert_eq!(projected_source.pixels()[14], [182, 70, 157, 238]);
        assert_eq!(scene.root.children[0].key, Some(Key::named("image")));
        assert!(matches!(scene.root.children[1].kind, NativeKind::Text(value) if value == sample));
        assert!(matches!(
            scene.root.children[2].kind,
            NativeKind::CellFallback("Cell content")
        ));
        assert_eq!(scene.time, Duration::from_millis(32));
    }

    #[test]
    fn software_oracle_detects_cell_reduction_erased_alpha_and_clip_changes() {
        let source = RgbaRaster::from_pixels(
            5,
            1,
            vec![
                [180, 30, 100, 255],
                [250, 1, 2, 0],
                [210, 100, 12, 128],
                [0, 255, 90, 255],
                [255, 20, 80, 255],
            ],
        )
        .unwrap();
        let clip = FramebufferRect {
            x: 1,
            y: 0,
            width: 3,
            height: 1,
        };
        let backdrop = (10, 20, 30);
        let render = |image: &RgbaRaster, clip| {
            let mut output = RgbRaster::new(5, 1);
            output.clear(backdrop);
            composite_source(&mut output, image, (0, 0), clip);
            output
        };
        let expected = [backdrop, backdrop, (110, 60, 21), (0, 255, 90), backdrop];
        assert_eq!(render(&source, clip).pixels(), expected);

        let terminal_sample = downscale_area(&source, 1, 1);
        assert_ne!(render(&terminal_sample, clip).pixels(), expected);

        let mut opaque = source.clone();
        opaque
            .pixels_mut()
            .iter_mut()
            .for_each(|pixel| pixel[3] = 255);
        assert_ne!(render(&opaque, clip).pixels(), expected);
        let unclipped = FramebufferRect {
            x: 0,
            width: 5,
            ..clip
        };
        assert_ne!(render(&source, unclipped).pixels(), expected);
    }

    #[test]
    fn native_hits_follow_order_clipping_modal_scope_and_frame_identity() {
        let world = screen()
            .child(button("Background").key("background").on_press(10))
            .overlay(
                modal("Decision")
                    .child(button("Review").key("review").on_press(20))
                    .child(
                        button("Disabled")
                            .key("disabled")
                            .disabled(true)
                            .on_press(99),
                    ),
            );
        let all = rect(0, 0, 40, 30);
        let overlapping = rect(8, 0, 8, 10);
        let regions = [
            target("background", all, all),
            target("review", rect(0, 0, 30, 10), rect(0, 0, 20, 10)),
            target("disabled", overlapping, all),
        ];
        let mut runtime = UiRuntime::new(skins::SWISS_SIGNAL);
        let scene = runtime
            .native_frame(&world, environment(), Duration::ZERO, frame_id(1))
            .unwrap();
        let map = NativeHitMap::new(&scene, &regions).unwrap();
        assert_eq!(map.target_at(12, 4), Some(&Key::named("disabled")));
        assert!(runtime.activate_native(&map, 12, 4).actions.is_empty());
        assert_eq!(map.target_at(25, 4), Some(&Key::named("background")));
        assert!(runtime.activate_native(&map, 25, 4).actions.is_empty());

        let mut other_view = UiRuntime::new(skins::SWISS_SIGNAL);
        other_view
            .native_frame(&world, environment(), Duration::ZERO, frame_id(1))
            .unwrap();
        assert!(other_view.activate_native(&map, 3, 4).actions.is_empty());

        let mut terminal = UiRuntime::new(skins::SWISS_SIGNAL);
        terminal
            .frame(&world, environment(), Duration::ZERO)
            .unwrap();
        let enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()));
        let expected = terminal.handle_event(&enter).actions;
        assert_eq!(expected, [20]);
        assert_eq!(runtime.activate_native(&map, 3, 4).actions, expected);
        assert!(runtime.activate_native(&map, 3, 4).actions.is_empty());

        let next = runtime
            .native_frame(&world, environment(), Duration::ZERO, frame_id(2))
            .unwrap();
        assert!(runtime.activate_native(&map, 3, 4).actions.is_empty());
        let current = NativeHitMap::new(&next, &regions).unwrap();
        assert_eq!(runtime.handle_native_event(&current, &enter).actions, [20]);
        assert!(runtime.activate_native(&current, 3, 4).actions.is_empty());
        runtime.invalidate_native_frame();
        assert!(runtime
            .handle_native_event(&current, &enter)
            .actions
            .is_empty());

        assert!(matches!(
            NativeHitMap::new(&scene, &[regions[1].clone(), regions[1].clone()]),
            Err(NativeHitError::DuplicateTarget(key)) if key == Key::named("review")
        ));
    }

    #[test]
    fn fallback_content_does_not_become_a_native_action() {
        let world = screen()
            .child(raw(Node::col()).key("legacy").on_press(99))
            .child(text("Verified approval").key("prose"))
            .child(button("Settings").key("settings").on_press(1));
        let mut runtime = UiRuntime::new(skins::SWISS_SIGNAL);
        let scene = runtime
            .native_frame(&world, environment(), Duration::ZERO, frame_id(1))
            .unwrap();
        let all = rect(0, 0, 20, 10);
        for invalid in ["legacy", "prose"] {
            assert!(matches!(
                NativeHitMap::new(&scene, &[target(invalid, all, all)]),
                Err(NativeHitError::UnknownTarget(key)) if key == Key::named(invalid)
            ));
        }
        assert_eq!(scene.focus, Some(Key::named("settings")));
        let enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()));
        assert_eq!(runtime.handle_event(&enter).actions, [1]);
    }

    #[test]
    fn native_keyboard_skips_unpainted_and_fully_clipped_targets() {
        let world = screen().children([
            button("First").key("first").on_press(1),
            button("Omitted").key("omitted").on_press(2),
            button("Clipped").key("clipped").on_press(3),
            button("Disabled")
                .key("disabled")
                .disabled(true)
                .on_press(4),
            button("Last").key("last").on_press(5),
        ]);
        let mut runtime = UiRuntime::new(skins::SWISS_SIGNAL);
        let scene = runtime
            .native_frame(&world, environment(), Duration::ZERO, frame_id(1))
            .unwrap();
        let clip = rect(0, 0, 20, 20);
        let map = NativeHitMap::new(
            &scene,
            &[
                target("first", rect(0, 0, 20, 5), clip),
                target("clipped", rect(0, 20, 20, 5), clip),
                target("disabled", rect(0, 5, 20, 5), clip),
                target("last", rect(0, 10, 20, 5), clip),
            ],
        )
        .unwrap();
        let key = |code, modifiers| Event::Key(KeyEvent::new(code, modifiers));
        let enter = key(KeyCode::Enter, KeyModifiers::empty());
        for hidden in ["omitted", "clipped"] {
            assert!(runtime.set_focus(&Key::named(hidden)));
            assert!(runtime.handle_native_event(&map, &enter).actions.is_empty());
        }

        assert!(runtime.set_focus(&Key::named("first")));
        let tab = key(KeyCode::Tab, KeyModifiers::empty());
        assert!(runtime.handle_native_event(&map, &tab).consumed);
        assert_eq!(runtime.focus(), Some(&Key::named("last")));
        let back_tab = key(KeyCode::Tab, KeyModifiers::SHIFT);
        assert!(runtime.handle_native_event(&map, &back_tab).consumed);
        assert_eq!(runtime.focus(), Some(&Key::named("first")));
        let right = key(KeyCode::Right, KeyModifiers::empty());
        assert!(runtime.handle_native_event(&map, &right).consumed);
        assert_eq!(runtime.handle_native_event(&map, &enter).actions, [5]);
    }

    #[test]
    fn native_escape_dismisses_a_modal_without_painted_targets() {
        let world = screen().overlay(
            modal("Decision")
                .on_dismiss(1)
                .child(button("Unpainted").on_press(2)),
        );
        let mut runtime = UiRuntime::new(skins::SWISS_SIGNAL);
        let scene = runtime
            .native_frame(&world, environment(), Duration::ZERO, frame_id(1))
            .unwrap();
        let map = NativeHitMap::new(&scene, &[]).unwrap();
        let enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()));
        let rejected = runtime.handle_native_event(&map, &enter);
        assert!(rejected.consumed);
        assert!(rejected.actions.is_empty());
        let escape = Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()));
        assert_eq!(runtime.handle_native_event(&map, &escape).actions, [1]);
    }
}
