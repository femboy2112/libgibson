//! Inspectable lowering to existing substrate objects.
use super::element::{area_cols, Element, ElementKind, Key};
use super::interaction::{Interaction, InteractionMap, ModalScope, UiError};
use super::motion::MotionRole;
use super::skin::{Chrome, ControlRole, ControlState, ResolvedSkin, Skin, UiEnvironment};
use super::style::{Density, Elevation, Emphasis, Tone};
use crate::input::area_cells;
use crate::{
    AlignItems, Cell, Dimension, Glyph, JustifyContent, Node, Rect, Style, Surface, SurfaceFx,
    TextAreaState, WrapMode,
};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) const MAX_UI_ELEMENTS: usize = 16_384;

/// Environment for constructing a semantic tree. All clocks are explicit.
///
/// Focus and motion are intentionally absent: they are reconciled *after* the
/// complete tree exists. A [`super::element::Component`] must express semantic
/// intent without inspecting a previous frame's presentation state. Use
/// [`super::element::presented`] for a custom ordinary node that needs the
/// current frame's reconciled [`PresentationCx`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildCx {
    pub skin: ResolvedSkin,
    pub environment: UiEnvironment,
    pub time: Duration,
}
impl BuildCx {
    pub fn new(skin: Skin, environment: UiEnvironment) -> Self {
        Self {
            skin: skin.resolve(&environment),
            environment,
            time: Duration::ZERO,
        }
    }
}

/// Reconciled context used only when lowering a complete semantic tree.
///
/// [`super::runtime::UiRuntime::frame`] prepares this after validating keys,
/// restoring modal focus, and resolving motion for the current frame. Explicit
/// callers can construct one for [`compile_presented`]. Custom [`super::element::presented`]
/// leaves see it during lowering and cannot change semantic metadata.
#[derive(Clone)]
pub struct PresentationCx {
    pub build: BuildCx,
    pub focused: Option<Key>,
    pub motions: BTreeMap<Key, Vec<SurfaceFx>>,
}

impl PresentationCx {
    /// A settled, unfocused presentation for an environment.
    pub fn new(build: BuildCx) -> Self {
        Self {
            build,
            focused: None,
            motions: BTreeMap::new(),
        }
    }
}

/// Only presentation-relevant semantic changes, never application data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementState {
    pub revision: u64,
    pub selected: bool,
    pub disabled: bool,
    pub modal: bool,
    pub motion: Option<MotionRole>,
}
/// One eligible pointer target found during metadata collection: its stable key,
/// whether it is disabled, and whether it is itself a modal barrier. The painted
/// tree names a target by storing this entry's index in [`Node::tag`], which is
/// how the painted rectangle and the semantic key finally meet (issue #127 /
/// Law L2). The target set is exactly the interactive controls and the modals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSpec {
    pub key: Key,
    pub disabled: bool,
    pub modal: bool,
}
/// The boundary is public: inspect or transform the node, or put it in a Scene.
pub struct Compiled<A> {
    pub node: Node,
    pub interactions: InteractionMap<A>,
    pub keys: BTreeMap<Key, ElementState>,
    /// Eligible pointer targets in lowering order; a node's [`Node::tag`] indexes
    /// this. Feed it to [`Compiled::hit_map`] to resolve painted cells to keys.
    pub targets: Vec<TargetSpec>,
    /// Experimental frame-local geometry join for explicit semantic keys.
    /// Produced by this lowering pass, including noninteractive elements.
    /// Paths locate the element's actual node through chrome/overlay wrappers.
    /// Structural edits to `node` invalidate this join; use it before such edits.
    pub geometry_paths: BTreeMap<Key, Vec<usize>>,
}
pub(crate) struct UiMetadata<A> {
    pub interactions: InteractionMap<A>,
    pub keys: BTreeMap<Key, ElementState>,
    pub targets: Vec<TargetSpec>,
    pub tags: HashMap<Key, u32>,
}

#[cfg(test)]
std::thread_local! {
    static METADATA_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn metadata_passes() -> usize {
    METADATA_PASSES.with(std::cell::Cell::get)
}

pub(crate) fn collect_metadata<A: Clone>(root: &Element<A>) -> Result<UiMetadata<A>, UiError> {
    #[cfg(test)]
    METADATA_PASSES.with(|passes| passes.set(passes.get() + 1));
    let mut out = UiMetadata {
        interactions: InteractionMap::default(),
        keys: BTreeMap::new(),
        targets: Vec::new(),
        tags: HashMap::new(),
    };
    collect(root, &mut vec![], None, false, &mut out)?;
    Ok(out)
}
pub(crate) fn key<A>(el: &Element<A>, path: &[usize]) -> Key {
    el.key.clone().unwrap_or_else(|| Key::Path(path.to_vec()))
}
fn collect<A: Clone>(
    el: &Element<A>,
    path: &mut Vec<usize>,
    modal: Option<Key>,
    disabled: bool,
    out: &mut UiMetadata<A>,
) -> Result<(), UiError> {
    if path.len() > 128 {
        return Err(UiError::TooDeep { limit: 128 });
    }
    if out.keys.len() >= MAX_UI_ELEMENTS {
        return Err(UiError::TooManyElements {
            limit: MAX_UI_ELEMENTS,
        });
    }
    let id = key(el, path);
    if !el.children.is_empty()
        && !matches!(
            el.kind,
            ElementKind::Screen
                | ElementKind::Row
                | ElementKind::Tabs
                | ElementKind::Column
                | ElementKind::FormRow(_)
                | ElementKind::Stack
                | ElementKind::Panel(_)
                | ElementKind::Card(_)
                | ElementKind::Section(_)
                | ElementKind::List
                | ElementKind::Modal(_)
                | ElementKind::ToastLane
                | ElementKind::Viewport(..)
        )
    {
        return Err(UiError::InvalidChildren(id));
    }
    if matches!(el.kind, ElementKind::Viewport(..)) && el.children.len() > 1 {
        return Err(UiError::InvalidViewport(id));
    }
    let disabled = disabled || el.disabled;
    let is_modal = matches!(el.kind, ElementKind::Modal(_));
    // The single predicate for "this element can receive a pointer action": an
    // input, or a handler-bearing element. Reused below for both the interaction
    // map and the target set so the two can never disagree about what is a target.
    let is_interactive = matches!(
        el.kind,
        ElementKind::Input { .. } | ElementKind::Area { .. }
    ) || el.on_press.is_some()
        || el.on_edit.is_some()
        || el.on_area_edit.is_some()
        || el.on_event.is_some();
    if out
        .keys
        .insert(
            id.clone(),
            ElementState {
                revision: el.revision,
                selected: el.selected,
                disabled,
                modal: is_modal,
                motion: el.motion,
            },
        )
        .is_some()
    {
        return Err(UiError::DuplicateKey(id));
    }
    // An eligible pointer target gets a slot in `targets` and a `tag` the lowering
    // pass will stamp onto its painted node. Keyed by `id`, which is unique here
    // (the DuplicateKey check above guarantees it), so each target has one tag.
    if is_interactive || is_modal {
        let idx = out.targets.len() as u32;
        out.targets.push(TargetSpec {
            key: id.clone(),
            disabled,
            modal: is_modal,
        });
        out.tags.insert(id.clone(), idx);
    }
    let scope = if is_modal {
        out.interactions.modals.push(ModalScope {
            key: id.clone(),
            parent: modal.clone(),
            on_dismiss: el.on_dismiss.clone(),
        });
        Some(id.clone())
    } else {
        modal
    };
    if is_interactive {
        out.interactions.entries.push(Interaction {
            key: id,
            disabled,
            modal: scope.clone(),
            on_press: el.on_press.clone(),
            input: match &el.kind {
                ElementKind::Input { state, .. } => Some(state.clone()),
                _ => None,
            },
            on_edit: el.on_edit.clone(),
            area: match &el.kind {
                ElementKind::Area { state, rows } => Some((state.clone(), area_cols(el), *rows)),
                _ => None,
            },
            on_area_edit: el.on_area_edit.clone(),
            on_event: el.on_event.clone(),
        });
    }
    if matches!(el.kind, ElementKind::ToastLane) {
        // The lane is inert: its toasts are validated (depth, children, duplicate keys among
        // themselves) into a scratch map that is then dropped, so none becomes a pointer or
        // focus target and none joins the frame's key set.
        let mut scratch = UiMetadata {
            interactions: InteractionMap::default(),
            keys: BTreeMap::new(),
            targets: Vec::new(),
            tags: HashMap::new(),
        };
        for (i, child) in el.children.iter().enumerate() {
            path.push(i);
            collect(child, path, None, true, &mut scratch)?;
            path.pop();
        }
    } else {
        for (i, child) in el.children.iter().enumerate() {
            path.push(i);
            collect(child, path, scope.clone(), disabled, out)?;
            path.pop();
        }
    }
    for (i, child) in el.overlays.iter().enumerate() {
        path.extend([usize::MAX, i]);
        collect(child, path, scope.clone(), disabled, out)?;
        path.pop();
        path.pop();
    }
    Ok(())
}

/// Compile without owning any terminal or mutating any application state.
/// This environment-only path is settled and unfocused. Use [`compile_presented`]
/// for explicit presentation state or [`super::runtime::UiRuntime::frame`] for
/// current-tree reconciliation.
/// Duplicate keys and excessive semantic-tree depth/size are rejected before lowering.
pub fn compile<A: Clone>(root: &Element<A>, cx: &BuildCx) -> Result<Compiled<A>, UiError> {
    compile_presented(root, &PresentationCx::new(*cx))
}

/// Pure lowering with explicit presentation state. Unlike a runtime frame, this
/// does not reconcile or validate that `focused` belongs to an enabled control;
/// the caller supplies that state intentionally. Structural validation still
/// runs before any custom presentation callback is invoked.
pub fn compile_presented<A: Clone>(
    root: &Element<A>,
    cx: &PresentationCx,
) -> Result<Compiled<A>, UiError> {
    let metadata = collect_metadata(root)?;
    Ok(lower_with_metadata(root, cx, metadata))
}

/// Both entry paths lower only after collecting and validating metadata once.
pub(crate) fn lower_with_metadata<A>(
    root: &Element<A>,
    cx: &PresentationCx,
    metadata: UiMetadata<A>,
) -> Compiled<A> {
    let mut section = 0;
    let mut geometry = Vec::new();
    let mut node = lower(
        root,
        cx,
        &mut vec![],
        &mut section,
        false,
        None,
        &metadata.tags,
        &mut geometry,
    );
    let mut geometry_paths = BTreeMap::new();
    collect_geometry(&mut node, &geometry, &mut geometry_paths);
    Compiled {
        node,
        interactions: metadata.interactions,
        keys: metadata.keys,
        targets: metadata.targets,
        geometry_paths,
    }
}

// During lowering, explicit-key roots carry temporary high-bit locators in the
// existing tag slot. Host interaction indices are below 16384 (metadata limit),
// and raw/presented imports clear all tags. No marker escapes this compilation:
// the final geometry walk restores the exact original target tag before publish.
// This follows actual wrapper construction without guessing semantic→Node paths
// or adding a second persistent identity field/registry to Node.
const GEOMETRY_MARKER: u32 = 1 << 31;
fn collect_geometry(
    node: &mut Node,
    records: &[(Key, Option<u32>)],
    out: &mut BTreeMap<Key, Vec<usize>>,
) {
    enum Visit<'a> {
        Enter(&'a mut Node, Option<usize>),
        Leave,
    }
    let mut path = Vec::new();
    let mut pending = vec![Visit::Enter(node, None)];
    while let Some(visit) = pending.pop() {
        match visit {
            Visit::Leave => {
                path.pop();
            }
            Visit::Enter(node, index) => {
                if let Some(index) = index {
                    path.push(index);
                }
                if let Some(tag) = node.tag.filter(|tag| tag & GEOMETRY_MARKER != 0) {
                    let (key, original_tag) = &records[(tag & !GEOMETRY_MARKER) as usize];
                    out.insert(key.clone(), path.clone());
                    node.tag = *original_tag;
                }
                pending.push(Visit::Leave);
                pending.extend(
                    node.children
                        .iter_mut()
                        .enumerate()
                        .rev()
                        .map(|(i, child)| Visit::Enter(child, Some(i))),
                );
            }
        }
    }
}

/// Raw/presented nodes have no provenance in this compilation's target table.
/// Clear even in-range indices: they could silently alias an unrelated action.
/// The semantic wrapper gets its legitimate host tag later in `lower_role`.
fn without_hit_tags(mut node: Node) -> Node {
    let mut pending = vec![&mut node];
    while let Some(current) = pending.pop() {
        current.tag = None;
        pending.extend(&mut current.children);
    }
    node
}

fn rule(cx: &PresentationCx, width: u16) -> Node {
    Node::text(
        cx.build.skin.glyphs.horizontal.repeat(width as usize),
        cx.build.skin.border,
    )
    .height(1.0)
    .min_width(0.0)
    .flex_shrink(0.0)
}
fn title(cx: &PresentationCx, value: &str, section: usize) -> String {
    let value = if cx.build.skin.typography.uppercase_titles {
        value.to_uppercase()
    } else {
        value.to_owned()
    };
    if cx.build.skin.typography.numbered_sections {
        format!("{section:02} / {value}")
    } else {
        value
    }
}

// Edges are ordinary positioned text, kept out of intrinsic layout. Their
// percent bounds are solved by Taffy against the actual local frame, including
// nested panels; no terminal-sized Surface or persistent post-process is used.
fn trailing_edges(
    cx: &PresentationCx,
    vertical: &str,
    bottom: Node,
    style: crate::Style,
) -> Vec<Node> {
    let right = Node::col()
        .percent_width(100.0)
        .percent_height(100.0)
        .padding_top(1.0)
        .align_items(AlignItems::End)
        .offset(0.0, 0.0)
        .child(
            Node::text_wrapped(
                vertical.repeat(cx.build.environment.height as usize),
                style,
                WrapMode::CharWrap,
            )
            .width(1.0)
            .percent_height(100.0)
            .min_height(0.0),
        );
    let bottom = Node::col()
        .percent_width(100.0)
        .percent_height(100.0)
        .justify_content(JustifyContent::End)
        .offset(0.0, 0.0)
        .child(bottom.height(1.0).percent_width(100.0).flex_shrink(0.0));
    vec![right, bottom]
}

fn beveled_window(cx: &PresentationCx, skin: &ResolvedSkin, window: Node) -> Node {
    let (_, _, left, right, horizontal, vertical) = skin.border_type.chars();
    let bottom = Node::row()
        .child(Node::text(left, skin.lowlight).width(1.0).flex_shrink(0.0))
        .child(
            Node::text(
                horizontal.repeat(cx.build.environment.width as usize),
                skin.lowlight,
            )
            .width(0.0)
            .flex_grow(1.0),
        )
        .child(Node::text(right, skin.lowlight).width(1.0).flex_shrink(0.0));
    let mut frame = Node::col().child(window.flex_grow(1.0));
    for edge in trailing_edges(cx, vertical, bottom, skin.lowlight) {
        frame.add_child(edge);
    }
    // The wrapper keeps the natural window size; the shadow is a separate
    // bounded silhouette, omitted when the application requests Compact.
    if skin.density == Density::Compact {
        return frame;
    }
    let mut shadow = Node::col()
        .padding_right(1.0)
        .padding_bottom(1.0)
        .child(frame.flex_grow(1.0));
    let bottom = Node::text(" ".repeat(cx.build.environment.width as usize), skin.shadow);
    for edge in trailing_edges(cx, " ", bottom, skin.shadow) {
        shadow.add_child(edge);
    }
    shadow
}
#[allow(clippy::too_many_arguments)]
fn container(
    cx: &PresentationCx,
    skin: &ResolvedSkin,
    value: &str,
    children: Vec<Node>,
    section: usize,
    spacing: (u16, u16),
    elevated: bool,
    inherit_floor: bool,
) -> Node {
    let (padding, gap) = spacing;
    let body = Node::col()
        .gap(gap as f32)
        .padding_axes(padding as f32, 0.0)
        .min_width(0.0)
        .children(children);
    let floor = |node: Node| {
        if inherit_floor {
            node.over_backdrop()
        } else {
            node
        }
    };
    match skin.chrome {
        Chrome::Window => {
            let window = Node::border_box(skin.border_type, skin.highlight)
                .background(skin.surface)
                .child(
                    Node::col()
                        .background(skin.title.bg.unwrap_or(skin.surface))
                        .child(
                            Node::text(
                                format!(" {}  {}", title(cx, value, section), skin.glyphs.close),
                                skin.title,
                            )
                            .height(1.0),
                        ),
                )
                .child(body);
            beveled_window(cx, skin, floor(window))
        }
        Chrome::Rail => {
            let content = Node::col()
                .child(
                    Node::text(
                        format!("{} {}", skin.glyphs.rail, title(cx, value, section)),
                        skin.title,
                    )
                    .height(1.0),
                )
                .child(body);
            if elevated {
                floor(
                    Node::border_box(skin.border_type, skin.border)
                        .background(skin.surface)
                        .child(content),
                )
            } else {
                floor(Node::col().background(skin.surface).child(content))
            }
        }
        Chrome::Editorial => {
            let content = floor(
                Node::col()
                    .background(skin.surface)
                    .child(rule(cx, cx.build.environment.width))
                    .child(Node::text(title(cx, value, section), skin.title).height(1.0))
                    .child(body),
            );
            if elevated {
                // A floating annotation needs a visible local boundary even in
                // Mono, where its paper background matches the dimmed page.
                floor(
                    Node::border_box(skin.border_type, skin.border)
                        .background(skin.surface)
                        .child(content),
                )
            } else {
                content
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn lower<A>(
    el: &Element<A>,
    cx: &PresentationCx,
    path: &mut Vec<usize>,
    section: &mut usize,
    disabled: bool,
    inherited_density: Option<Density>,
    tags: &HashMap<Key, u32>,
    geometry: &mut Vec<(Key, Option<u32>)>,
) -> Node {
    lower_role(
        el,
        cx,
        path,
        section,
        disabled,
        inherited_density,
        None,
        tags,
        geometry,
    )
}

#[allow(clippy::too_many_arguments)]
fn lower_role<A>(
    el: &Element<A>,
    cx: &PresentationCx,
    path: &mut Vec<usize>,
    section: &mut usize,
    disabled: bool,
    inherited_density: Option<Density>,
    control_role: Option<ControlRole>,
    tags: &HashMap<Key, u32>,
    geometry: &mut Vec<(Key, Option<u32>)>,
) -> Node {
    let id = key(el, path);
    let disabled = disabled || el.disabled;
    let density = el
        .density
        .or(inherited_density)
        .unwrap_or(cx.build.skin.density);
    let (skin_gap, skin_padding) = cx.build.skin.spacing.resolve(density);
    let gap = el.layout.gap.unwrap_or(skin_gap);
    let padding = el.layout.padding.unwrap_or(skin_padding);
    let focused = !disabled && cx.focused.as_ref() == Some(&id);
    let style = if disabled {
        cx.build.skin.style(el.tone, Emphasis::Faint)
    } else {
        cx.build.skin.style(el.tone, el.emphasis)
    };
    let mut chrome_skin = cx.build.skin;
    chrome_skin.density = density;
    // Tone changes the semantic chrome while retaining its title-bar treatment.
    if el.tone != Tone::Neutral {
        if chrome_skin.chrome == Chrome::Window {
            // The title remains light on a tone-colored title bar. Applying a
            // dark semantic foreground to the existing plum bar loses contrast.
            if cx.build.environment.color_depth != crate::ColorDepth::Mono {
                chrome_skin.title.bg = style.fg.or(chrome_skin.title.bg);
            }
        } else {
            chrome_skin.title.fg = style.fg;
            chrome_skin.highlight = style.bold();
        }
        chrome_skin.border = style;
    }
    if matches!(el.emphasis, Emphasis::Faint | Emphasis::Muted) {
        chrome_skin.title = chrome_skin.title.dim();
    }
    let item_section = if matches!(
        el.kind,
        ElementKind::Panel(_)
            | ElementKind::Card(_)
            | ElementKind::Section(_)
            | ElementKind::Modal(_)
    ) {
        *section += 1;
        el.number.map(usize::from).unwrap_or(*section)
    } else {
        0
    };
    let mut children: Vec<Node> = el
        .children
        .iter()
        .enumerate()
        .map(|(i, child)| {
            path.push(i);
            let n = lower_role(
                child,
                cx,
                path,
                section,
                disabled,
                Some(density),
                matches!(el.kind, ElementKind::Tabs).then_some(ControlRole::Tab),
                tags,
                geometry,
            );
            path.pop();
            n
        })
        .collect();
    // A horizontal semantic row allocates unspecified bases by grow weight.
    // Explicit widths and responsive columns retain ordinary dimensions.
    if matches!(el.kind, ElementKind::Row | ElementKind::Tabs)
        && el
            .layout
            .breakpoint
            .is_none_or(|b| cx.build.environment.width >= b)
    {
        for (child, semantic) in children.iter_mut().zip(&el.children) {
            if semantic.layout.width.is_none()
                && semantic.layout.percent_width.is_none()
                && semantic.layout.grow.is_some_and(|g| g > 0.0)
            {
                child.layout_style.width = Dimension::Length(0.0);
            }
        }
    }
    if !matches!(
        el.kind,
        ElementKind::Row | ElementKind::Tabs | ElementKind::Stack
    ) {
        align_form_labels(&mut children, &el.children, cx.build.environment.width);
    }
    let available = cx
        .build
        .environment
        .width
        .saturating_sub(2 * padding.min(cx.build.environment.width / 2));
    let width = el.layout.width.unwrap_or(24).min(available);
    let mut node = match &el.kind {
        ElementKind::Screen => Node::col()
            .background(cx.build.skin.background)
            .width(cx.build.environment.width as f32)
            .padding(padding as f32)
            .gap(gap as f32)
            .children(children),
        ElementKind::Row | ElementKind::Tabs => if el
            .layout
            .breakpoint
            .is_some_and(|b| cx.build.environment.width < b)
        {
            Node::col()
        } else {
            Node::row()
        }
        .gap(gap as f32)
        .children(children),
        ElementKind::Column | ElementKind::List => Node::col().gap(gap as f32).children(children),
        ElementKind::Stack => Node::stack().children(children),
        ElementKind::Spacer => Node::col(),
        ElementKind::Text(s) => Node::text_wrapped(s, style, WrapMode::WordWrap),
        ElementKind::Label(s) => Node::text(s, style).height(1.0),
        ElementKind::RichLabel(line) => rich_label_node(line, style),
        ElementKind::TonedLabel(spans) => {
            let line = crate::cell::Line::from_spans(
                spans
                    .iter()
                    .map(|s| {
                        crate::cell::Span::styled(
                            s.text.as_str(),
                            cx.build.skin.style(s.tone, s.emphasis),
                        )
                    })
                    .collect(),
            );
            rich_label_node(&line, style)
        }
        ElementKind::Image {
            fitted,
            max,
            alt,
            encoder,
        } => {
            let width = el.layout.width.unwrap_or(max.0).min(max.0).min(available);
            let mut img = if *encoder == crate::glyph::CellEncoder::HalfBlock {
                cx.build.skin.image(fitted, max.1, alt, width)
            } else {
                cx.build
                    .skin
                    .image_encoded(fitted, *encoder, max.1, alt, width)
            };
            // Source-preserving lowering (kitty graphics route, design section 12):
            // a `pixel_image` element keeps its `Arc<RgbaRaster>`; carry it on the
            // lowered frame beside the fitted cells so the terminal adapter can route
            // the box to pixels. Inert for layout/paint — the fallback stays
            // byte-identical. Only when the box realized as the half-block image
            // (not alt text), matching `skin.image`'s own 20x6 threshold, so an
            // alt-text box is never silently turned into a pixel box.
            if let Some(source) = el.image_source() {
                let cols = width.min(cx.build.environment.width);
                let rows = max.1;
                if cols >= 20 && rows >= 6 {
                    let fallback = img.children.clone();
                    img.pixel_source = Some(crate::node::PixelSource {
                        raster: std::sync::Arc::clone(source),
                        cols,
                        rows,
                        fallback,
                        key: el.image_key(),
                        fit: el.image_fit(),
                        show_through: el.image_show_through(),
                        // Resolved by the presentation driver after layout (seam #146 route C);
                        // a bare lowering carries none.
                        stage_bake: None,
                    });
                }
            }
            img
        }
        ElementKind::Heading(s) => Node::text(
            s,
            if el.tone == Tone::Neutral {
                style.overlay(cx.build.skin.title).bold()
            } else {
                style.bold()
            },
        )
        .height(1.0),
        ElementKind::Code(s) => Node::text(
            s,
            if el.tone == Tone::Neutral {
                style.overlay(cx.build.skin.styles.code)
            } else {
                style
            },
        ),
        ElementKind::Divider => rule(cx, cx.build.environment.width),
        ElementKind::Panel(s) | ElementKind::Card(s) | ElementKind::Section(s) => container(
            cx,
            &chrome_skin,
            s,
            children,
            item_section,
            (padding, gap),
            el.elevation != Elevation::Flat,
            el.background_inherit,
        ),
        ElementKind::Status(s) => Node::text(
            format!("{} {s}", cx.build.skin.status_marker(el.tone)),
            style,
        )
        .height(1.0),
        ElementKind::Badge(s) => Node::text(format!(" {s} "), style.reverse()).height(1.0),
        ElementKind::Button(s) | ElementKind::Choice(s) => cx.build.skin.control(
            s,
            control_role.unwrap_or(if matches!(el.kind, ElementKind::Choice(_)) {
                ControlRole::Choice
            } else {
                ControlRole::Button
            }),
            ControlState {
                focused,
                selected: el.selected,
                disabled,
            },
            style,
        ),
        ElementKind::Toggle(s) => {
            // The marker is the text; selection styling rides on the base style
            // so no extra selected glyph shifts the `[x]`.
            let base = if el.selected {
                style.overlay(cx.build.skin.selection)
            } else {
                style
            };
            cx.build.skin.control(
                &format!("[{}] {s}", if el.selected { "x" } else { " " }),
                ControlRole::Choice,
                ControlState {
                    focused,
                    selected: false,
                    disabled,
                },
                base,
            )
        }
        ElementKind::FormRow(label) => form_row_node(cx, el, label, style, children),
        ElementKind::Input { state, placeholder } => {
            let input_style = if cx.build.skin.chrome == Chrome::Window {
                style.bg(cx.build.skin.well)
            } else {
                style
            };
            let input = if focused {
                {
                    let mut input = Node::text_input(
                        &state.text,
                        state.cursor_grapheme,
                        placeholder.as_deref(),
                        input_style,
                    )
                    .scroll_offset(state.scroll_offset)
                    .height(1.0);
                    if let crate::NodeKind::TextInput {
                        placeholder_style,
                        cursor_style,
                        ..
                    } = &mut input.kind
                    {
                        *placeholder_style = if cx.build.skin.chrome == Chrome::Window {
                            cx.build.skin.styles.muted.bg(cx.build.skin.well)
                        } else {
                            cx.build.skin.styles.muted
                        };
                        *cursor_style = cx.build.skin.selection;
                    }
                    input
                }
            } else {
                // An inactive editor lowers to ordinary text, so it cannot steal
                // the substrate's single hardware cursor from the focused one.
                Node::text(
                    if state.text.is_empty() {
                        placeholder.as_deref().unwrap_or("")
                    } else {
                        &state.text
                    },
                    if state.text.is_empty() {
                        if cx.build.skin.chrome == Chrome::Window {
                            cx.build.skin.styles.muted.bg(cx.build.skin.well)
                        } else {
                            cx.build.skin.styles.muted
                        }
                    } else {
                        input_style
                    },
                )
                .height(1.0)
            };
            if cx.build.skin.chrome == Chrome::Window {
                cx.build.skin.instrument_well(input, focused)
            } else {
                input
            }
        }
        // The painter shares `visual_rows(cols)` with editing, so wrap, cursor and paint
        // cannot disagree. `cols` is the element's `.width(n)`, never the parent's.
        ElementKind::Area { state, rows } => {
            let (state, cols, rows) = (state.clone(), area_cols(el), *rows);
            let cursor = focused.then_some(cx.build.skin.selection);
            Node::canvas(move |rect| paint_text_area(&state, cols, rows, style, cursor, rect))
                .width(cols as f32)
                .height(rows as f32)
        }
        ElementKind::Progress { label, fraction } => {
            cx.build.skin.progress(label, *fraction, width)
        }
        ElementKind::ProgressSteps { label, done, total } => {
            cx.build.skin.progress_steps(label, *done, *total, width)
        }
        ElementKind::Sparkline(values) => cx.build.skin.sparkline(values, width),
        ElementKind::Table { headers, rows } => {
            let cols = headers
                .len()
                .max(rows.iter().map(Vec::len).max().unwrap_or(0));
            let make_row = |values: &[String], head: bool| {
                let mut row = Node::row().gap(2.0);
                for i in 0..cols {
                    row = row.child(
                        Node::text(
                            values.get(i).map(String::as_str).unwrap_or(""),
                            if head { cx.build.skin.title } else { style },
                        )
                        .percent_width(100.0 / cols.max(1) as f32)
                        .min_width(0.0)
                        .height(1.0),
                    );
                }
                row.height(1.0)
            };
            let mut table = Node::col()
                .child(make_row(headers, true))
                .child(rule(cx, cx.build.environment.width));
            for row in rows {
                table = table.child(make_row(row, false));
            }
            table
        }
        ElementKind::Modal(s) => {
            let w = el.layout.width.unwrap_or(52);
            let mut panel = container(
                cx,
                &chrome_skin,
                s,
                children,
                item_section,
                (padding, gap),
                true,
                false,
            )
            .percent_width(90.0)
            .max_width(w as f32);
            // Height: an explicit `.height(n)` is authoritative; otherwise the
            // modal sizes to its CONTENT (`Dimension::Auto`, the Node default).
            // The old fixed-12 default silently capped content at ~9 rows — 12
            // children showed 9, 30 children still showed 9, with no scroll and
            // no warning (PULSAR-2 FRICTION §5). Both paths are bounded by the
            // `max_height: 90%` below, so a modal never exceeds the viewport and
            // overflow beyond that hard bound clips deterministically — the
            // smallest coherent contract (not a scroll container / window
            // manager). It never pretends all children fit when they do not.
            if let Some(h) = el.layout.height {
                panel = panel.height(h as f32);
            }
            panel.layout_style.max_height = Dimension::Percent(90.0);
            if let Some(effects) = cx.motions.get(&id) {
                panel = panel.post_process(effects.clone());
            }
            panel = panel.post_process(el.effects.clone());
            // Percent constraints are resolved by ordinary Taffy against the
            // containing overlay, including local panels and nested modals.
            Node::col()
                .percent_width(100.0)
                .percent_height(100.0)
                .align_items(AlignItems::Center)
                .justify_content(JustifyContent::Center)
                .child(
                    Node::dim()
                        .percent_width(100.0)
                        .percent_height(100.0)
                        .offset(0.0, 0.0),
                )
                .child(panel)
        }
        ElementKind::Toast(s) => {
            let w = el.layout.width.unwrap_or(36);
            let h = el.layout.height.unwrap_or(3);
            let skin = &cx.build.skin;
            let content = format!("{} {s}", skin.status_marker(el.tone));
            let mut panel = match skin.chrome {
                Chrome::Window => {
                    let mut compact = *skin;
                    compact.density = Density::Compact;
                    beveled_window(
                        cx,
                        &compact,
                        Node::border_box(skin.border_type, skin.highlight)
                            .background(skin.surface)
                            .child(Node::text(content, style)),
                    )
                }
                Chrome::Rail => Node::row()
                    .background(skin.well)
                    .padding_axes(1.0, 0.0)
                    .align_items(AlignItems::Center)
                    .child(
                        Node::text(skin.glyphs.rail, style.bg(skin.well).bold())
                            .width(1.0)
                            .height(1.0),
                    )
                    .child(
                        Node::text_wrapped(content, style.bg(skin.well), WrapMode::WordWrap)
                            .min_width(0.0)
                            .flex_grow(1.0),
                    ),
                Chrome::Editorial => Node::col()
                    .background(skin.surface)
                    .child(rule(cx, w))
                    .child(Node::text_wrapped(content, style, WrapMode::WordWrap).min_width(0.0)),
            }
            .percent_width(100.0)
            .max_width(w as f32)
            .height(h as f32);
            panel.layout_style.max_height = Dimension::Percent(100.0);
            if let Some(effects) = cx.motions.get(&id) {
                panel = panel.post_process(effects.clone());
            }
            panel = panel.post_process(el.effects.clone());
            Node::col()
                .percent_width(100.0)
                .percent_height(100.0)
                .align_items(AlignItems::End)
                .justify_content(JustifyContent::End)
                .child(panel)
        }
        ElementKind::ToastLane => {
            let skin = &cx.build.skin;
            let counter = match skin.chrome {
                Chrome::Rail => style.bg(skin.well),
                Chrome::Window | Chrome::Editorial => style.bg(skin.surface),
            };
            let toasts: Vec<(Node, u16)> = children
                .into_iter()
                .zip(&el.children)
                .map(|(node, toast)| (node, toast.layout.height.unwrap_or(TOAST_ROWS)))
                .collect();
            // The host's height is only known after layout, so the fill rule runs when the
            // canvas paints, against the rectangle layout gave it (design note section 4).
            Node::canvas(move |rect| lane_surface(rect, &toasts, counter))
                .percent_width(100.0)
                .percent_height(100.0)
        }
        ElementKind::Viewport(x, y, _) => Node::viewport(*x, *y).children(children),
        ElementKind::Raw(raw) => {
            let mut n = without_hit_tags((**raw).clone());
            n.children.extend(children);
            n
        }
        ElementKind::Presented(build) => without_hit_tags(build(cx)),
    };
    // Generic background intent (seam #146): if the author asked this element to ride the
    // backdrop, carry that onto its painted node. Resolved at paint time, so it overrides
    // the opaque skin-surface background the resolved styles inject above.
    if el.background_inherit {
        node = node.over_backdrop();
    }
    // Interior-text variant (seam #146 W2): reach the skin-baked per-cell Norton background on
    // grammar-INTERIOR text, which `over_backdrop` (outer node only) cannot. Marks every interior
    // Text/RichText/TextInput node Inherit; boxes/borders/chrome stay Paint. Composes with the
    // outer-node intent above. Default = Paint byte-identical when unset.
    if el.background_inherit_text {
        node = node.over_backdrop_text();
    }
    if matches!(el.kind, ElementKind::Row | ElementKind::Tabs)
        && el
            .layout
            .breakpoint
            .is_none_or(|b| cx.build.environment.width >= b)
        && el
            .children
            .iter()
            .any(|c| c.layout.grow.is_some_and(|g| g > 0.0))
    {
        node = node.percent_width(100.0);
    }
    // Raw nodes preserve their own layout until a builder explicitly overrides it.
    if !matches!(el.kind, ElementKind::Raw(_) | ElementKind::Presented(_)) {
        node = node.min_width(0.0).flex_shrink(0.0);
    }
    if !matches!(el.kind, ElementKind::Modal(_) | ElementKind::Toast(_)) {
        if let Some(w) = el.layout.width {
            node = node.width(w as f32);
        }
        if let Some(h) = el.layout.height {
            node = node.height(h as f32);
        }
        // Proportional sizing (issue #36) lowers to Taffy percent dimensions.
        if let Some(pw) = el.layout.percent_width {
            node = node.percent_width(pw);
        }
        if let Some(ph) = el.layout.percent_height {
            node = node.percent_height(ph);
        }
    }
    if let Some(grow) = el.layout.grow {
        node = node.flex_grow(grow).flex_shrink(1.0);
    }
    if let Some(gap) = el.layout.gap {
        node = node.gap(gap as f32);
    }
    if let Some(pad) = el.layout.padding {
        if !matches!(
            el.kind,
            ElementKind::Panel(_)
                | ElementKind::Card(_)
                | ElementKind::Section(_)
                | ElementKind::Modal(_)
        ) {
            node = node.padding(pad as f32);
        }
    }
    if !matches!(el.kind, ElementKind::Modal(_) | ElementKind::Toast(_)) {
        if let Some(effects) = cx.motions.get(&id) {
            node = node.post_process(effects.clone());
        }
        node = node.post_process(el.effects.clone());
    }
    // Stamp this element's semantic identity onto its painted node *before* the
    // overlay wrapper below (which is an identity-less `Node::col`), so the tag
    // rides with el's real node, not the inert wrapper (issue #127 / Law L2).
    if let Some(&idx) = tags.get(&id) {
        node.tag = Some(idx);
    }
    if let Some(explicit_key) = &el.key {
        let marker = GEOMETRY_MARKER | geometry.len() as u32;
        geometry.push((explicit_key.clone(), node.tag));
        node.tag = Some(marker);
    }
    if !el.overlays.is_empty() {
        // An in-flow base plus absolute overlay children keeps intrinsic sizing.
        // A Stack makes *all* children absolute, so using it here would discard
        // the base's natural size. Transfer outer constraints to the wrapper.
        let original = node.layout_style.clone();
        let mut layers = Node::col();
        layers.layout_style.width = original.width;
        layers.layout_style.height = original.height;
        layers.layout_style.min_width = original.min_width;
        layers.layout_style.max_width = original.max_width;
        layers.layout_style.min_height = original.min_height;
        layers.layout_style.max_height = original.max_height;
        layers.layout_style.flex_grow = original.flex_grow;
        layers.layout_style.flex_shrink = original.flex_shrink;
        layers.layout_style.absolute = original.absolute;
        layers.layout_style.offset_x = original.offset_x;
        layers.layout_style.offset_y = original.offset_y;
        if matches!(el.kind, ElementKind::Screen) && el.layout.height.is_none() {
            layers = layers.height(cx.build.environment.height as f32);
        }
        node.layout_style.absolute = false;
        node.layout_style.offset_x = 0.0;
        node.layout_style.offset_y = 0.0;
        node.layout_style.flex_grow = 0.0;
        if original.width != Dimension::Auto {
            node.layout_style.width = Dimension::Percent(100.0);
        }
        if original.height != Dimension::Auto {
            node.layout_style.height = Dimension::Percent(100.0);
        }
        layers = layers.child(node);
        for (i, overlay) in el.overlays.iter().enumerate() {
            path.extend([usize::MAX, i]);
            let mut floating = lower(
                overlay,
                cx,
                path,
                section,
                disabled,
                Some(density),
                tags,
                geometry,
            );
            // Mount out of flow without erasing an expert Node's local offset.
            floating.layout_style.absolute = true;
            layers = layers.child(floating);
            path.pop();
            path.pop();
        }
        node = layers;
    }
    if let (Some(message), false) = (&el.error, matches!(el.kind, ElementKind::FormRow(_))) {
        node = Node::col().child(node).child(error_node(cx, message));
    }
    node
}

/// Narrow terminals stack a form row's label above its control.
const FORM_ROW_STACK_BELOW: u16 = 80;
/// Columns between the label column and the control.
const FORM_ROW_GAP: u16 = 2;

/// One `Tone::Danger` row, clipped on the right, never wrapped.
fn error_node(cx: &PresentationCx, message: &str) -> Node {
    Node::text(message, cx.build.skin.style(Tone::Danger, Emphasis::Normal))
        .height(1.0)
        .min_width(0.0)
        .flex_shrink(1.0)
}

fn form_row_node<A>(
    cx: &PresentationCx,
    el: &Element<A>,
    label: &str,
    style: Style,
    controls: Vec<Node>,
) -> Node {
    let mut line = Node::row().min_width(0.0).flex_shrink(1.0);
    for control in controls {
        line = line.child(control);
    }
    if let Some(hint) = &el.hint {
        line = line.child(
            Node::text(format!("  {hint}"), cx.build.skin.styles.faint)
                .height(1.0)
                .min_width(0.0)
                .flex_shrink(1.0),
        );
    }
    let mut right = Node::col().child(line);
    if let Some(message) = &el.error {
        right = right.child(error_node(cx, message));
    }
    let label_node = Node::text(label, style).height(1.0).min_width(0.0);
    if cx.build.environment.width < FORM_ROW_STACK_BELOW {
        Node::col().percent_width(100.0).child(label_node).child(
            Node::row()
                .child(Node::text("  ", style).width(2.0).height(1.0))
                .child(right.min_width(0.0).flex_shrink(1.0)),
        )
    } else {
        // `align_form_labels` widens this to the shared label column.
        let own = crate::text::display_width(label) as f32 + FORM_ROW_GAP as f32;
        Node::row()
            .percent_width(100.0)
            .child(label_node.width(own).flex_shrink(0.0))
            .child(right.min_width(0.0).flex_grow(1.0).flex_shrink(1.0))
    }
}

/// Give sibling [`form_row`]s one label column: the longest label plus the gap,
/// capped so the control keeps at least half the width.
fn align_form_labels<A>(nodes: &mut [Node], rows: &[Element<A>], width: u16) {
    if width < FORM_ROW_STACK_BELOW {
        return;
    }
    let is_row =
        |r: &Element<A>| matches!(r.kind, ElementKind::FormRow(_)) && r.overlays.is_empty();
    let widest = rows
        .iter()
        .filter_map(|r| match &r.kind {
            ElementKind::FormRow(label) if is_row(r) => Some(crate::text::display_width(label)),
            _ => None,
        })
        .max();
    let Some(widest) = widest else { return };
    let column = (widest + FORM_ROW_GAP as usize).min((width / 2) as usize) as f32;
    for (node, row) in nodes.iter_mut().zip(rows) {
        if is_row(row) {
            if let Some(label) = node.children.first_mut() {
                label.layout_style.width = Dimension::Length(column);
            }
        }
    }
}

/// A toast's default height in rows, shared by lowering and the lane's fill rule.
const TOAST_ROWS: u16 = 3;

/// What a lane draws for a host `host` rows high: how many leading toasts, and the counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LaneCounter {
    /// Every toast fits: no counter.
    None,
    /// The newest toast alone, with a right-aligned " +N" on its top row.
    Inline(usize),
    /// A one-row "+N more" directly below the last drawn toast.
    Below(usize),
}

/// The design note's fill rule (section 3): `(drawn toasts, counter)` for toast `heights`
/// (newest first) in a host `host` rows high. `(0, None)` draws nothing.
fn lane_plan(heights: &[u16], host: u16) -> (usize, LaneCounter) {
    let host = u32::from(host);
    let total: u32 = heights.iter().map(|&h| u32::from(h)).sum();
    let Some(&newest) = heights.first() else {
        return (0, LaneCounter::None);
    };
    let newest = u32::from(newest);
    if total <= host {
        return (heights.len(), LaneCounter::None);
    }
    if host < newest {
        return (0, LaneCounter::None);
    }
    if host <= newest {
        // The newest fits exactly (host == newest) but not with a counter row under it.
        return (1, LaneCounter::Inline(heights.len() - 1));
    }
    let mut remaining = host;
    let mut drawn = 0;
    for &h in heights {
        let h = u32::from(h);
        // The toast must fit in `remaining - 1`, keeping one row for the counter.
        if h >= remaining {
            break;
        }
        remaining -= h;
        drawn += 1;
    }
    (drawn, LaneCounter::Below(heights.len() - drawn))
}

/// Lays out `node` in a `width` x `height` box and paints it onto a transparent surface.
fn lane_box(mut node: Node, width: u16, height: u16) -> crate::Surface {
    node.layout_style.width = Dimension::Length(f32::from(width));
    node.layout_style.height = Dimension::Length(f32::from(height));
    let mut out = crate::Surface::new_transparent(width, height);
    if crate::layout::compute_layout(&mut node, width, height).is_ok() {
        crate::painter::paint(&node, &mut out);
    }
    out
}

/// Paints a toast lane into a transparent surface the size of its host rectangle: toasts from
/// the top, each at its own height and right-aligned, then the counter the fill rule asks for.
fn lane_surface(
    rect: crate::surface::Rect,
    toasts: &[(Node, u16)],
    counter: crate::Style,
) -> crate::Surface {
    let (width, height) = (rect.width, rect.height);
    let mut out = crate::Surface::new_transparent(width, height);
    if width == 0 || height == 0 {
        return out;
    }
    let heights: Vec<u16> = toasts.iter().map(|(_, h)| *h).collect();
    let (drawn, tail) = lane_plan(&heights, height);
    let mut y = 0u16;
    for (node, h) in toasts.iter().take(drawn) {
        if *h > 0 {
            out.blit_transparent_at(&lane_box(node.clone(), width, *h), 0, y);
        }
        y += *h;
    }
    let (text, row) = match tail {
        LaneCounter::None => return out,
        LaneCounter::Inline(n) => (format!(" +{n}"), 0),
        LaneCounter::Below(n) => (format!("+{n} more"), y),
    };
    let line = Node::col()
        .align_items(AlignItems::End)
        .child(Node::text(text, counter).height(1.0));
    out.blit_transparent_at(&lane_box(line, width, 1), 0, row);
    out
}

/// One row: nothing from the first line break on (later spans included), and no
/// control characters, so layout measures exactly what the painter paints.
fn rich_label_node(line: &crate::cell::Line, style: crate::Style) -> Node {
    let mut line = line.clone();
    let mut ended = false;
    line.spans.retain_mut(|span| {
        if ended {
            return false;
        }
        let text = span.text.as_str();
        let kept = match text.find(['\r', '\n']) {
            Some(at) => {
                ended = true;
                &text[..at]
            }
            None => text,
        };
        if kept.len() != text.len() || kept.chars().any(char::is_control) {
            let clean: String = kept.chars().filter(|c| !c.is_control()).collect();
            span.text = clean.as_str().into();
        }
        span.style = style.overlay(span.style);
        true
    });
    Node::rich_text_wrapped(crate::cell::RichText::from(line), WrapMode::NoWrap).height(1.0)
}

/// Paints the visible rows of a text area into a transparent surface the size of
/// `rect`: graphemes at their running column (a TAB as four blank cells), and, when
/// `cursor` is set, the software cursor as `style.overlay(cursor)` over the glyph at
/// the cursor or, at the end of a row, over a space. Only `state.visual_rows(cols)`
/// decides where anything goes.
fn paint_text_area(
    state: &TextAreaState,
    cols: u16,
    rows: u16,
    style: Style,
    cursor: Option<Style>,
    rect: Rect,
) -> Surface {
    let mut surface = Surface::new_transparent(rect.width, rect.height);
    let gs: Vec<&str> = state.text.graphemes(true).collect();
    let cursor_g = state.cursor_grapheme.min(gs.len());
    let (cursor_row, cursor_col) = state.cursor_rc(cols);
    let visible = state
        .visual_rows(cols)
        .into_iter()
        .enumerate()
        .skip(state.scroll_row)
        .take(usize::from(rows));
    for (y, (row_index, vr)) in visible.enumerate() {
        let Ok(y) = u16::try_from(y) else { break };
        let mut col = 0usize;
        for (idx, g) in gs.iter().enumerate().take(vr.end).skip(vr.start) {
            let cell_style = match cursor {
                Some(c) if idx == cursor_g => style.overlay(c),
                _ => style,
            };
            area_cells(g, |text, w| {
                if let Ok(x) = u16::try_from(col) {
                    surface.set_cell(x, y, Cell::new(Glyph::new(text), cell_style));
                }
                col += w;
            });
        }
        // The insertion point after a row's last grapheme has no glyph to decorate.
        if let Some(c) = cursor {
            if row_index == cursor_row && cursor_g >= vr.end {
                if let Ok(x) = u16::try_from(cursor_col) {
                    surface.set_cell(x, y, Cell::space(style.overlay(c)));
                }
            }
        }
    }
    surface
}

#[cfg(test)]
mod visual_tests {
    use super::*;
    use crate::ui::{
        button, label, modal, panel, row, screen, skins, text_input, MotionPreference,
    };
    use crate::{compute_layout, paint, ColorDepth, SubcellGlyphMode, Surface, TextInputState};

    #[test]
    fn narrow_editorial_modal_separates_its_ordinal_from_the_underlay() {
        for glyph_mode in [SubcellGlyphMode::Braille2x4, SubcellGlyphMode::Ascii] {
            let environment = UiEnvironment {
                width: 36,
                height: 18,
                color_depth: ColorDepth::Mono,
                glyph_mode,
                motion: MotionPreference::None,
            };
            let cx = BuildCx::new(skins::SWISS_SIGNAL, environment);
            let tree: Element<()> = screen()
                .height(18)
                .child(
                    panel("Active mission")
                        .number(2)
                        .child(label("Underlay text")),
                )
                .overlay(
                    modal("Review")
                        .number(7)
                        .child(label("Approve simulated patch?"))
                        .child(button("Approve").on_press(())),
                );
            let mut node = compile(&tree, &cx).unwrap().node;
            compute_layout(&mut node, 36, 18).unwrap();
            let mut surface = Surface::new(36, 18);
            paint(&node, &mut surface);
            let title_row = (0..18)
                .map(|y| {
                    (0..36)
                        .map(|x| surface.get(x, y).unwrap().glyph.grapheme.as_str())
                        .collect::<String>()
                })
                .find(|row| row.contains("07 / REVIEW"))
                .expect("dialog title must fit");
            let prefix = title_row.split("07 / REVIEW").next().unwrap();
            assert!(
                prefix.ends_with(if glyph_mode == SubcellGlyphMode::Ascii {
                    '|'
                } else {
                    '┃'
                }),
                "dialog ordinal must have a local edge, got {title_row:?}"
            );
        }
    }

    #[test]
    fn vapor_bevel_keeps_corners_local_and_inset_editor_keeps_cursor() {
        for width in [17, 38, 39] {
            for color_depth in [ColorDepth::Mono, ColorDepth::TrueColor] {
                let environment = UiEnvironment {
                    width,
                    height: 10,
                    color_depth,
                    motion: MotionPreference::None,
                    ..UiEnvironment::default()
                };
                let mut cx = PresentationCx::new(BuildCx::new(skins::VAPOR95, environment));
                cx.focused = Some(Key::from("editor"));
                let tree = panel("Window")
                    .density(Density::Compact)
                    .width(width)
                    .child(
                        text_input(&TextInputState::with_text("READY"))
                            .key("editor")
                            .on_edit(|_| ()),
                    );
                let mut node = compile_presented(&tree, &cx).unwrap().node;
                compute_layout(&mut node, width, 10).unwrap();
                let mut surface = Surface::new(width, 10);
                let cursor = paint(&node, &mut surface)
                    .cursor_position
                    .expect("well lost editor cursor");
                assert_eq!(surface.get(0, 0).unwrap().glyph.grapheme.as_str(), "╔");
                assert_eq!(
                    surface.get(width - 1, 0).unwrap().glyph.grapheme.as_str(),
                    "╗"
                );
                assert_eq!(
                    surface.get(width - 1, 3).unwrap().glyph.grapheme.as_str(),
                    "╝"
                );
                assert_ne!(
                    surface.get(0, 1).unwrap().style,
                    surface.get(width - 1, 1).unwrap().style
                );
                assert!(cursor.0 > 1 && cursor.0 < width - 1);
                assert_eq!(cursor.1, 2);
            }
        }
    }

    #[test]
    fn stretched_vapor_window_fills_its_frame_instead_of_exposing_screen_background() {
        let environment = UiEnvironment {
            width: 60,
            height: 20,
            motion: MotionPreference::None,
            ..UiEnvironment::default()
        };
        let cx = BuildCx::new(skins::VAPOR95, environment);
        let tree: Element<()> = row()
            .height(12)
            .gap(1)
            .child(
                panel("Short")
                    .density(Density::Normal)
                    .grow(1.0)
                    .child(label("Ready")),
            )
            .child(
                panel("Long")
                    .density(Density::Normal)
                    .grow(1.0)
                    .child(label("Work")),
            );
        let mut node = compile(&tree, &cx).unwrap().node;
        compute_layout(&mut node, 60, 20).unwrap();
        let mut surface = Surface::new(60, 20);
        paint(&node, &mut surface);
        assert_eq!(surface.get(3, 8).unwrap().style.bg, Some(cx.skin.surface));
        assert_eq!(surface.get(35, 8).unwrap().style.bg, Some(cx.skin.surface));
    }
}
