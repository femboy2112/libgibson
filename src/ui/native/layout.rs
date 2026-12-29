//! Logical layout for native scenes, using the same flexbox solver as the terminal
//! adapter with independent geometry and caller-supplied text measurement.

use super::viewport::{NativeViewportRegion, ViewportBlock};
use super::{
    LogicalRect, NativeHitError, NativeHitMap, NativeKind, NativeNode, NativeScene, NativeViewport,
    NativeViewportPosition, PaintedTarget,
};
use crate::TextAreaState;
use std::borrow::Cow;
use taffy::geometry::{Point, Rect, Size};
use taffy::prelude::*;
use taffy::TaffyError;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    Body,
    Heading,
    Code,
    Control,
    Editor,
    Status,
}

/// Text metrics are expressed in logical units. Either intrinsic measurement
/// (no width), minimum content, or an actual wrapping constraint is requested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextWidth {
    Intrinsic,
    MinContent,
    Wrapped(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutMetrics {
    /// Conversion for legacy column-based hints and explicit viewport offsets.
    pub column: u16,
    /// Conversion for legacy row-based hints and explicit viewport offsets.
    pub line: u16,
    pub gap: u16,
    pub control_padding: u16,
    pub panel_padding: u16,
}

impl Default for LayoutMetrics {
    fn default() -> Self {
        Self {
            column: 8,
            line: 20,
            gap: 8,
            control_padding: 8,
            panel_padding: 16,
        }
    }
}

#[derive(Clone)]
struct Label<'a> {
    text: Cow<'a, str>,
    role: TextRole,
    caret: Option<(usize, usize)>,
}

pub struct PlacedText<'a> {
    pub text: Cow<'a, str>,
    pub role: TextRole,
    pub bounds: LogicalRect,
    /// Multiline editor caret as `(line, byte offset)` in the displayed text.
    /// The shared editor already wrapped these lines.
    pub caret: Option<(usize, usize)>,
}

/// One item in back-to-front order. Renderers use bounds for geometry and
/// intersect with the clip for every draw and hit.
pub struct PlacedNode<'scene, 'tree> {
    pub node: &'scene NativeNode<'tree>,
    pub bounds: LogicalRect,
    pub clip: LogicalRect,
    pub label: Option<PlacedText<'scene>>,
    /// The inherited clip behind a modal surface, for drawing a scrim.
    pub backdrop: Option<LogicalRect>,
    pub viewport: Option<NativeViewport>,
    descendants_end: usize,
}

/// The resolved items and target rectangles for one layout. Key names play
/// no part in measurement, arrangement or paint order.
pub struct NativeDisplayList<'scene, 'tree> {
    scene: &'scene NativeScene<'tree>,
    items: Vec<PlacedNode<'scene, 'tree>>,
}

impl<'scene, 'tree> NativeDisplayList<'scene, 'tree> {
    pub fn items(&self) -> &[PlacedNode<'scene, 'tree>] {
        &self.items
    }

    /// Candidates for a renderer that paints every visible item and its
    /// opaque surfaces. A partially occluded control is omitted rather than
    /// allowing activation through a higher surface.
    pub fn targets(&self) -> Vec<PaintedTarget> {
        self.items
            .iter()
            .filter_map(|item| {
                let key = item.node.key.as_ref()?;
                if !item.node.is_target || item.node.disabled {
                    return None;
                }
                if self.covered(item) {
                    return None;
                }
                Some(PaintedTarget {
                    key: key.clone(),
                    bounds: item.bounds,
                    clip: item.clip,
                })
            })
            .collect()
    }

    /// Bind activation and scroll regions to the scene that generated this list.
    pub fn hit_map(&self) -> Result<NativeHitMap, NativeHitError> {
        let viewports = self
            .items
            .iter()
            .filter_map(|item| {
                let viewport = item.viewport.as_ref()?;
                let key = item.node.key.as_ref()?;
                if !item.node.scroll_eligible || self.covered(item) {
                    return None;
                }
                Some(NativeViewportRegion {
                    key: key.clone(),
                    clip: item.clip,
                    viewport: viewport.clone(),
                })
            })
            .collect();
        NativeHitMap::with_viewports(self.scene, &self.targets(), viewports)
    }

    fn covered(&self, item: &PlacedNode<'_, '_>) -> bool {
        self.items[item.descendants_end..].iter().any(|later| {
            opaque(later.node.kind) && item.clip.overlaps(later.clip)
                || later
                    .backdrop
                    .is_some_and(|bounds| item.clip.overlaps(bounds))
        })
    }
}

/// The default software painter fills these boxes. Any backend using the
/// display list's target geometry must honor the same opaque surfaces.
pub fn opaque(kind: NativeKind<'_>) -> bool {
    matches!(
        kind,
        NativeKind::Modal(_)
            | NativeKind::Panel(_)
            | NativeKind::Input(..)
            | NativeKind::TextArea(..)
            | NativeKind::Button(_)
            | NativeKind::Choice(_)
            | NativeKind::Toggle(_)
    )
}

struct Entry<'scene, 'tree> {
    node: &'scene NativeNode<'tree>,
    id: NodeId,
    label: Option<(NodeId, Label<'scene>)>,
    children: Vec<Self>,
}

type Measure<'f> = dyn FnMut(TextRole, &str, TextWidth) -> (f32, f32) + 'f;
type FlexTree<'scene> = TaffyTree<Label<'scene>>;

struct Arrange<'scene, 'tree, 'f> {
    metrics: LayoutMetrics,
    viewport: LogicalRect,
    items: Vec<PlacedNode<'scene, 'tree>>,
    measure: &'f mut Measure<'f>,
}

/// Resolve a semantic scene in device-independent logical units. A platform
/// supplies its text metrics and applies DPI only when painting to pixels.
pub fn arrange<'scene, 'tree>(
    scene: &'scene NativeScene<'tree>,
    viewport: (u32, u32),
    metrics: LayoutMetrics,
    mut measure: impl FnMut(TextRole, &str, TextWidth) -> (f32, f32),
) -> Result<NativeDisplayList<'scene, 'tree>, TaffyError> {
    let viewport = LogicalRect {
        x: 0,
        y: 0,
        width: viewport.0.min(65_535),
        height: viewport.1.min(65_535),
    };
    let mut layout = Arrange {
        metrics,
        viewport,
        items: Vec::new(),
        measure: &mut measure,
    };
    let mut flex = FlexTree::new();
    let root = layout.build(&mut flex, &scene.root)?;
    let mut style = flex.style(root.id)?.clone();
    style.size = Size {
        width: Dimension::length(viewport.width as f32),
        height: Dimension::length(viewport.height as f32),
    };
    flex.set_style(root.id, style)?;
    layout.measure_tree(&mut flex, root.id, viewport)?;
    layout.place(&flex, root, Point { x: 0.0, y: 0.0 }, viewport, false)?;
    Ok(NativeDisplayList {
        scene,
        items: layout.items,
    })
}

impl<'scene, 'tree> Arrange<'scene, 'tree, '_> {
    fn build(
        &self,
        flex: &mut FlexTree<'scene>,
        node: &'scene NativeNode<'tree>,
    ) -> Result<Entry<'scene, 'tree>, TaffyError> {
        let mut children = Vec::with_capacity(node.children.len());
        let mut ids = Vec::new();
        let mut label = None;
        let max_rows = self.viewport.height / u32::from(self.metrics.line.max(1)) + 1;
        if let Some(value) = text(node, max_rows as usize) {
            let id = flex.new_leaf_with_context(
                Style {
                    min_size: Size {
                        width: LengthPercentageAuto::length(0.0),
                        height: LengthPercentageAuto::length(0.0),
                    },
                    flex_shrink: 0.0,
                    ..Style::default()
                },
                value.clone(),
            )?;
            ids.push(id);
            label = Some((id, value));
        }

        for child in &node.children {
            let entry = self.build(flex, child)?;
            if matches!(node.kind, NativeKind::Stack | NativeKind::Viewport { .. }) {
                let mut style = flex.style(entry.id)?.clone();
                if matches!(node.kind, NativeKind::Stack) {
                    style.position = Position::Absolute;
                    let zero = LengthPercentageAuto::length(0.0);
                    style.inset = Rect {
                        left: zero,
                        right: zero,
                        top: zero,
                        bottom: zero,
                    };
                } else {
                    // A viewport clips its content at the view edge instead of
                    // shrinking the world into its visible bounds.
                    style.flex_shrink = 0.0;
                }
                flex.set_style(entry.id, style)?;
            }
            ids.push(entry.id);
            children.push(entry);
        }
        let style = self.style(node);
        let id = if ids.is_empty() {
            flex.new_leaf(style)?
        } else {
            flex.new_with_children(style, &ids)?
        };
        Ok(Entry {
            node,
            id,
            label,
            children,
        })
    }

    fn style(&self, node: &NativeNode<'_>) -> Style {
        let hint = node.layout;
        let row = matches!(node.kind, NativeKind::Row)
            && hint.breakpoint_columns.is_none_or(|cols| {
                self.viewport.width >= u32::from(cols) * u32::from(self.metrics.column)
            });
        let pad = hint.padding_cells.map_or_else(
            || match node.kind {
                NativeKind::Modal(_) | NativeKind::Panel(_) => {
                    f32::from(self.metrics.panel_padding)
                }
                NativeKind::Input(..)
                | NativeKind::TextArea(..)
                | NativeKind::Button(_)
                | NativeKind::Choice(_)
                | NativeKind::Toggle(_) => f32::from(self.metrics.control_padding),
                _ => 0.0,
            },
            |pad| f32::from(pad) * f32::from(self.metrics.column),
        );
        let gap = hint.gap_cells.map_or(f32::from(self.metrics.gap), |gap| {
            f32::from(gap) * f32::from(self.metrics.column)
        });
        let (mut width, mut height) = (Dimension::auto(), Dimension::auto());
        match node.kind {
            NativeKind::Image(source, _) => {
                // Width has a natural source-derived size. Flexbox applies
                // the aspect ratio when an axis remains automatic.
                width = Dimension::length(f32::from(source.width()));
            }
            NativeKind::Input(..) => width = Dimension::length(220.0),
            NativeKind::TextArea(_, columns, _) => {
                width = Dimension::length(f32::from(columns) * f32::from(self.metrics.column));
            }
            NativeKind::Divider => height = Dimension::length(1.0),
            _ => {}
        }
        width = dimension(
            hint.width_columns,
            hint.percent_width,
            self.metrics.column,
            width,
        );
        height = dimension(
            hint.height_rows,
            hint.percent_height,
            self.metrics.line,
            height,
        );
        Style {
            position: Position::Relative,
            flex_direction: if row {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            },
            flex_wrap: if row {
                FlexWrap::Wrap
            } else {
                FlexWrap::NoWrap
            },
            flex_shrink: 1.0,
            flex_grow: hint
                .grow
                .filter(|value| value.is_finite())
                .unwrap_or_default()
                .max(0.0),
            size: Size { width, height },
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::length(0.0),
            },
            max_size: Size {
                width: LengthPercentageAuto::percent(1.0),
                height: LengthPercentageAuto::auto(),
            },
            aspect_ratio: match node.kind {
                NativeKind::Image(source, _) if source.height() != 0 => {
                    Some(f32::from(source.width()) / f32::from(source.height()))
                }
                _ => None,
            },
            gap: Size {
                width: LengthPercentage::length(gap),
                height: LengthPercentage::length(gap),
            },
            padding: Rect {
                left: LengthPercentage::length(pad),
                right: LengthPercentage::length(pad),
                top: LengthPercentage::length(pad),
                bottom: LengthPercentage::length(pad),
            },
            ..Style::default()
        }
    }

    fn measure_tree(
        &mut self,
        flex: &mut FlexTree<'scene>,
        id: NodeId,
        room: LogicalRect,
    ) -> Result<(), TaffyError> {
        flex.compute_layout_with_measure(
            id,
            Size {
                width: AvailableSpace::Definite(room.width as f32),
                height: AvailableSpace::Definite(room.height as f32),
            },
            |input, _, label, style| {
                taffy::compute_leaf_layout(
                    input,
                    style,
                    |_, _| 0.0,
                    |known, room| {
                        let Some(label) = label else {
                            return Size::ZERO;
                        };
                        let width = match (known.width, room.width) {
                            _ if label.caret.is_some() => TextWidth::Intrinsic,
                            (Some(width), _) | (_, AvailableSpace::Definite(width)) => {
                                TextWidth::Wrapped(width.max(0.0))
                            }
                            (_, AvailableSpace::MinContent) => TextWidth::MinContent,
                            (_, AvailableSpace::MaxContent) => TextWidth::Intrinsic,
                        };
                        let (w, h) = (self.measure)(label.role, &label.text, width);
                        Size {
                            width: known.width.unwrap_or(sanitize_measure(w)),
                            height: known.height.unwrap_or(sanitize_measure(h)),
                        }
                    },
                )
            },
        )
    }

    fn place(
        &mut self,
        flex: &FlexTree<'scene>,
        entry: Entry<'scene, 'tree>,
        parent: Point<f32>,
        parent_clip: LogicalRect,
        overlay: bool,
    ) -> Result<(), TaffyError> {
        let shape = flex.layout(entry.id)?;
        let location = origin(parent, shape.location);
        let bounds = rectangle(location, shape.size);
        let clip = intersect(bounds, parent_clip);
        if clip.width == 0 || clip.height == 0 {
            return Ok(());
        }
        let viewport = match entry.node.kind {
            NativeKind::Viewport {
                native: Some(position),
                ..
            } => Some(scroll_geometry(flex, &entry, position, bounds.height)?),
            _ => None,
        };
        let children_origin = match entry.node.kind {
            NativeKind::Viewport { column, row, .. } => Point {
                x: location.x - column as f32 * f32::from(self.metrics.column),
                y: location.y
                    - viewport.as_ref().map_or_else(
                        || row as f32 * f32::from(self.metrics.line),
                        |scroll| scroll.offset as f32,
                    ),
            },
            _ => location,
        };
        let label = entry
            .label
            .map(|(id, label)| {
                let placed = flex.layout(id)?;
                Ok::<_, TaffyError>(PlacedText {
                    text: label.text,
                    role: label.role,
                    bounds: rectangle(origin(location, placed.location), placed.size),
                    caret: label.caret,
                })
            })
            .transpose()?;
        let index = self.items.len();
        self.items.push(PlacedNode {
            node: entry.node,
            bounds,
            clip,
            label,
            backdrop: (overlay && matches!(entry.node.kind, NativeKind::Modal(_)))
                .then_some(parent_clip),
            viewport,
            descendants_end: 0,
        });
        for child in entry.children {
            self.place(flex, child, children_origin, clip, false)?;
        }
        for node in &entry.node.overlays {
            self.place_overlay(node, clip)?;
        }
        self.items[index].descendants_end = self.items.len();
        Ok(())
    }

    fn place_overlay(
        &mut self,
        node: &'scene NativeNode<'tree>,
        clip: LogicalRect,
    ) -> Result<(), TaffyError> {
        let mut flex = FlexTree::new();
        let entry = self.build(&mut flex, node)?;
        let mut style = flex.style(entry.id)?.clone();
        let inset = u32::from(self.metrics.panel_padding);
        let width = clip.width.saturating_sub(inset.saturating_mul(2));
        let height = clip.height.saturating_sub(inset.saturating_mul(2));
        style.max_size = Size {
            width: LengthPercentageAuto::length(width as f32),
            height: LengthPercentageAuto::length(height as f32),
        };
        if style.size.width == Dimension::auto() && matches!(node.kind, NativeKind::Modal(_)) {
            style.size.width = Dimension::length(width.min(480) as f32);
        }
        flex.set_style(entry.id, style)?;
        self.measure_tree(&mut flex, entry.id, clip)?;
        let size = flex.layout(entry.id)?.size;
        let parent = Point {
            x: clip.x as f32 + (clip.width as f32 - size.width).max(0.0) / 2.0,
            y: clip.y as f32 + (clip.height as f32 - size.height).max(0.0) / 2.0,
        };
        self.place(&flex, entry, parent, clip, true)
    }
}

fn scroll_geometry(
    flex: &FlexTree<'_>,
    viewport: &Entry<'_, '_>,
    position: &NativeViewportPosition,
    height: u32,
) -> Result<NativeViewport, TaffyError> {
    let Some(content) = viewport.children.first() else {
        return Ok(NativeViewport::new(position, height, 0, Vec::new()));
    };
    let shape = flex.layout(content.id)?;
    let extent = bounded_offset((shape.location.y + shape.size.height).round());
    let mut blocks = Vec::new();
    for child in &content.children {
        let Some(key) = child
            .node
            .key
            .as_ref()
            .filter(|key| !matches!(key, super::Key::Path(_)))
        else {
            continue;
        };
        let block = flex.layout(child.id)?;
        let top = bounded_offset((shape.location.y + block.location.y).round());
        let bottom =
            bounded_offset((shape.location.y + block.location.y + block.size.height).round());
        let height = bottom.min(extent).saturating_sub(top);
        if height > 0 {
            blocks.push(ViewportBlock {
                key: key.clone(),
                top,
                height,
            });
        }
    }
    Ok(NativeViewport::new(position, height, extent, blocks))
}

fn bounded_offset(value: f32) -> u32 {
    // Layout positions remain exactly representable when translated back to f32.
    value.clamp(0.0, 16_777_216.0) as u32
}

fn sanitize_measure(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 65_535.0)
    } else {
        0.0
    }
}

fn dimension(cells: Option<u16>, percent: Option<f32>, unit: u16, default: Dimension) -> Dimension {
    if let Some(cells) = cells {
        Dimension::length(f32::from(cells) * f32::from(unit))
    } else if let Some(percent) = percent.filter(|p| p.is_finite()) {
        Dimension::percent(percent.clamp(0.0, 100.0) / 100.0)
    } else {
        default
    }
}

fn text<'scene>(node: &'scene NativeNode<'_>, max_rows: usize) -> Option<Label<'scene>> {
    let (text, role) = match node.kind {
        NativeKind::Text(text) => (text.into(), TextRole::Body),
        NativeKind::Heading(text) | NativeKind::Modal(text) | NativeKind::Panel(text) => {
            (text.into(), TextRole::Heading)
        }
        NativeKind::Status(text) => (text.into(), TextRole::Status),
        NativeKind::Code(text) => (text.into(), TextRole::Code),
        NativeKind::RichLabel(line) => (line.plain_text().into(), TextRole::Body),
        NativeKind::TonedLabel(spans) => (
            spans
                .iter()
                .map(|span| span.text())
                .collect::<String>()
                .into(),
            TextRole::Body,
        ),
        NativeKind::Button(text) | NativeKind::Choice(text) => (text.into(), TextRole::Control),
        NativeKind::Toggle(text) => (
            format!("{} · {text}", if node.selected { "On" } else { "Off" }).into(),
            TextRole::Control,
        ),
        NativeKind::Input(state, placeholder) => (
            if state.text.is_empty() {
                placeholder.unwrap_or(" ").into()
            } else {
                state.text.as_str().into()
            },
            TextRole::Editor,
        ),
        NativeKind::TextArea(state, columns, rows) => {
            return Some(area_label(state, columns, usize::from(rows).min(max_rows)));
        }
        NativeKind::CellFallback(label) => (
            format!("{label} · terminal presentation").into(),
            TextRole::Status,
        ),
        _ => return None,
    };
    Some(Label {
        text,
        role,
        caret: None,
    })
}

fn area_label(state: &TextAreaState, columns: u16, rows: usize) -> Label<'static> {
    let rows = rows.max(1);
    let visual = state.visual_rows(columns);
    let offsets: Vec<_> = state
        .text
        .grapheme_indices(true)
        .map(|(offset, _)| offset)
        .chain([state.text.len()])
        .collect();
    let cursor = state.cursor_grapheme.min(offsets.len() - 1);
    let cursor_row = visual.partition_point(|row| row.start <= cursor) - 1;
    let start_row = state
        .scroll_row
        .clamp(cursor_row.saturating_sub(rows - 1), cursor_row);
    let mut content = String::new();
    for row in start_row..start_row + rows {
        if row != start_row {
            content.push('\n');
        }
        if let Some(row) = visual.get(row) {
            content.push_str(&state.text[offsets[row.start]..offsets[row.end]]);
        }
        // Shape empty rows too, including the last line of a trailing newline.
        content.push(' ');
    }
    Label {
        text: content.into(),
        role: TextRole::Editor,
        caret: Some((
            cursor_row - start_row,
            offsets[cursor] - offsets[visual[cursor_row].start],
        )),
    }
}

fn origin(parent: Point<f32>, child: Point<f32>) -> Point<f32> {
    Point {
        x: parent.x + child.x,
        y: parent.y + child.y,
    }
}

fn rectangle(origin: Point<f32>, size: Size<f32>) -> LogicalRect {
    let x = origin.x.round() as i32;
    let y = origin.y.round() as i32;
    LogicalRect {
        x,
        y,
        width: ((origin.x + size.width).round() as i64 - i64::from(x)).max(0) as u32,
        height: ((origin.y + size.height).round() as i64 - i64::from(y)).max(0) as u32,
    }
}

pub fn intersect(a: LogicalRect, b: LogicalRect) -> LogicalRect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (i64::from(a.x) + i64::from(a.width)).min(i64::from(b.x) + i64::from(b.width));
    let bottom = (i64::from(a.y) + i64::from(a.height)).min(i64::from(b.y) + i64::from(b.height));
    LogicalRect {
        x,
        y,
        width: (right - i64::from(x)).max(0) as u32,
        height: (bottom - i64::from(y)).max(0) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::prelude::{
        button, column, modal, panel, row, screen, stack, text, viewport, Element,
    };
    use crate::ui::{skins, Key, UiEnvironment, UiRuntime};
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
                super::super::NativeFrameId {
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

    #[test]
    fn semantic_order_and_breakpoint_resolve_unfamiliar_keys() {
        let make_tree = |keys: [&str; 2]| {
            screen().child(row().responsive(30).children([
                button("Short").key(keys[0]).on_press(1),
                button("Longer instrument label").key(keys[1]).on_press(2),
            ]))
        };
        let mut runtime = UiRuntime::new(skins::BLACK_ICE);
        let tree = make_tree(["q19α", "s/rail?"]);
        let scene = frame(&mut runtime, &tree);
        let wide = layout(&scene, 480);
        let narrow = layout(&scene, 160);
        let get = |list: &NativeDisplayList<'_, '_>, key: &str| item(list, key).bounds;
        let first = get(&wide, "q19α");
        let second = get(&wide, "s/rail?");
        assert_eq!(first.y, second.y);
        assert!(first.width < second.width && second.x >= first.x + first.width as i32);
        assert!(get(&narrow, "s/rail?").y > get(&narrow, "q19α").y);

        let tree = make_tree(["s/rail?", "q19α"]);
        let scene = frame(&mut runtime, &tree);
        let reordered = layout(&scene, 480);
        assert_eq!(get(&reordered, "s/rail?"), first);
        assert_eq!(get(&reordered, "q19α"), second);
    }

    #[test]
    fn viewport_offsets_clip_bounds_and_hidden_targets() {
        let tree = screen().child(
            viewport(0, 2)
                .height(3)
                .percent_width(60.0)
                .child(column().gap(0).children([
                    button("Before").key("before").height(2).on_press(1),
                    button("Inside").key("inside").height(2).on_press(2),
                    button("Edge").key("edge").height(2).on_press(3),
                    button("After").key("after").height(2).on_press(4),
                ]))
                .key("lens"),
        );
        let mut runtime = UiRuntime::new(skins::BLACK_ICE);
        let scene = frame(&mut runtime, &tree);
        let list = layout(&scene, 400);
        assert_eq!(item(&list, "lens").bounds.width, 240);
        assert_eq!(item(&list, "inside").bounds.y, 0);
        assert_eq!(item(&list, "edge").bounds.height, 40);
        assert_eq!(item(&list, "edge").clip.height, 20);
        let map = super::super::NativeHitMap::new(&scene, &list.targets()).unwrap();
        assert!(!map.is_visible(&Key::named("before")));
        assert!(!map.is_visible(&Key::named("after")));
        assert_eq!(map.target_at(2, 59), Some(&Key::named("edge")));
        assert_eq!(map.target_at(2, 60), None);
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

    #[test]
    fn modal_and_opaque_stack_occlude_actions_at_their_actual_paint_order() {
        let tree = screen()
            .child(stack().height(4).children([
                button("Under").key("concealed").on_press(1),
                panel("Opaque").key("cover"),
            ]))
            .child(button("Background").key("background").on_press(2));
        let mut runtime = UiRuntime::new(skins::BLACK_ICE);
        let scene = frame(&mut runtime, &tree);
        let list = layout(&scene, 480);
        let map = super::super::NativeHitMap::new(&scene, &list.targets()).unwrap();
        assert!(!map.is_visible(&Key::named("concealed")));
        assert!(map.is_visible(&Key::named("background")));

        let tree = tree.overlay(
            modal("Restricted instrument")
                .on_dismiss(3)
                .child(button("Close").key("close").on_press(3)),
        );
        let scene = frame(&mut runtime, &tree);
        let list = layout(&scene, 480);
        let map = super::super::NativeHitMap::new(&scene, &list.targets()).unwrap();
        assert!(!map.is_visible(&Key::named("background")));
        let button = item(&list, "close").clip;
        assert_eq!(
            runtime
                .activate_native(&map, button.x + 1, button.y + 1)
                .actions,
            [3]
        );
    }
}
