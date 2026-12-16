use crate::cell::{Line, RichText, Span};
use crate::node::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LayoutStyle, Node, NodeKind, WrapMode,
};
use crate::surface::Rect;
use crate::text::display_width;
use taffy::geometry::Rect as TaffyRect;
use taffy::prelude::*;
use taffy::style::{
    AlignItems as TaffyAlignItems, Dimension as TaffyDimension,
    FlexDirection as TaffyFlexDirection, JustifyContent as TaffyJustifyContent, LengthPercentage,
    LengthPercentageAuto, Position,
};
use unicode_segmentation::UnicodeSegmentation;

// Actual invocation counts for the Stage/Context integration unit receipt only.
// No counter or new API is present in a normal library build.
#[cfg(test)]
std::thread_local! {
    static LAYOUT_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
#[cfg(test)]
pub(crate) fn layout_passes() -> usize {
    LAYOUT_PASSES.with(|n| n.get())
}
#[cfg(test)]
pub(crate) fn reset_layout_passes() {
    LAYOUT_PASSES.with(|n| n.set(0));
}

/// Wraps text into lines according to the specified wrap mode and maximum width.
pub fn wrap_text(text: &str, wrap: WrapMode, max_width: u16) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }

    let mut lines = Vec::new();

    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            lines.push(String::new());
            continue;
        }

        match wrap {
            WrapMode::NoWrap => {
                lines.push(raw_line.to_string());
            }
            WrapMode::CharWrap => {
                let mut current = String::new();
                let mut current_w = 0;

                for g in raw_line.graphemes(true) {
                    let gw = display_width(g) as u16;
                    if current_w + gw > max_width && current_w > 0 {
                        lines.push(current);
                        current = String::new();
                        current_w = 0;
                    }
                    current.push_str(g);
                    current_w += gw;
                }
                if !current.is_empty() || lines.is_empty() {
                    lines.push(current);
                }
            }
            WrapMode::WordWrap => {
                let mut current = String::new();
                let mut current_w = 0;

                let words = raw_line.split_inclusive(' ');
                for word in words {
                    let word_w = display_width(word) as u16;
                    if current_w + word_w > max_width && current_w > 0 {
                        lines.push(current.trim_end_matches(' ').to_string());
                        current = String::new();
                        current_w = 0;
                    }

                    // If a single word is wider than max_width, break it by characters
                    if word_w > max_width {
                        for g in word.graphemes(true) {
                            let gw = display_width(g) as u16;
                            if current_w + gw > max_width && current_w > 0 {
                                lines.push(current);
                                current = String::new();
                                current_w = 0;
                            }
                            current.push_str(g);
                            current_w += gw;
                        }
                    } else {
                        current.push_str(word);
                        current_w += word_w;
                    }
                }
                if !current.is_empty() {
                    lines.push(current.trim_end_matches(' ').to_string());
                }
            }
        }
    }

    if lines.is_empty() {
        lines.push(String::new());
    }

    lines
}

/// The number of rows `text` occupies when word-wrapped at `width` cells, exactly as
/// `ui::text(text)` paints it: the same wrapping as `wrap_text(text, WrapMode::WordWrap, width)`.
///
/// Edge cases:
/// - `width == 0` follows `wrap_text` at width 0, which puts each grapheme on its own row,
///   so `"abc"` is 3 (never 0 for non-empty text).
/// - Empty text is 1 row, as `wrap_text` returns one empty line.
/// - A trailing `"\n"` adds a blank final row: `"a\n"` is 2.
/// - The result saturates at `u16::MAX` instead of wrapping.
/// - A wide glyph is never split, even where it is wider than `width`.
///
/// Recipe: captions and any text that may exceed one row use `ui::text()`, never `label()`
/// (a label is one clipped row); size boxes with `measure_wrapped`.
pub fn measure_wrapped(text: &str, width: u16) -> u16 {
    u16::try_from(wrap_text(text, WrapMode::WordWrap, width).len()).unwrap_or(u16::MAX)
}

/// Wraps rich text into lines according to the specified wrap mode and maximum width,
/// preserving span styles across word wraps.
pub fn wrap_rich_text(rich: &RichText, wrap: WrapMode, max_width: u16) -> Vec<Line> {
    if rich.lines.is_empty() {
        return vec![Line::new()];
    }

    let mut result = Vec::new();

    for line in &rich.lines {
        if line.spans.is_empty() {
            result.push(Line::new().align(line.align));
            continue;
        }

        match wrap {
            WrapMode::NoWrap => {
                result.push(line.clone());
            }
            WrapMode::CharWrap => {
                let mut current = Line::new().align(line.align);
                let mut current_w: u16 = 0;

                for span in &line.spans {
                    for g in span.text.graphemes(true) {
                        let gw = display_width(g) as u16;
                        if current_w + gw > max_width && current_w > 0 {
                            result.push(current);
                            current = Line::new().align(line.align);
                            current_w = 0;
                        }
                        current.push(Span::styled(g, span.style));
                        current_w += gw;
                    }
                }
                if !current.spans.is_empty() || result.is_empty() {
                    result.push(current);
                }
            }
            WrapMode::WordWrap => {
                let mut current = Line::new().align(line.align);
                let mut current_w: u16 = 0;

                for span in &line.spans {
                    let words = span.text.split_inclusive(' ');
                    for word in words {
                        let word_w = display_width(word) as u16;

                        if current_w + word_w > max_width && current_w > 0 {
                            result.push(current);
                            current = Line::new().align(line.align);
                            current_w = 0;
                        }

                        if word == " " && current_w == 0 {
                            continue;
                        }

                        if word_w > max_width {
                            for g in word.graphemes(true) {
                                let gw = display_width(g) as u16;
                                if current_w + gw > max_width && current_w > 0 {
                                    result.push(current);
                                    current = Line::new().align(line.align);
                                    current_w = 0;
                                }
                                current.push(Span::styled(g, span.style));
                                current_w += gw;
                            }
                        } else {
                            current.push(Span::styled(word, span.style));
                            current_w += word_w;
                        }
                    }
                }
                if !current.spans.is_empty() {
                    result.push(current);
                }
            }
        }
    }

    if result.is_empty() {
        result.push(Line::new());
    }

    result
}

fn convert_dimension(dim: Dimension) -> TaffyDimension {
    match dim {
        Dimension::Auto => TaffyDimension::auto(),
        Dimension::Length(l) => TaffyDimension::length(l),
        Dimension::Percent(p) => TaffyDimension::percent(p / 100.0),
    }
}

fn convert_length_percentage_auto(dim: Dimension) -> LengthPercentageAuto {
    match dim {
        Dimension::Auto => LengthPercentageAuto::auto(),
        Dimension::Length(l) => LengthPercentageAuto::length(l),
        Dimension::Percent(p) => LengthPercentageAuto::percent(p / 100.0),
    }
}

#[allow(clippy::field_reassign_with_default)]
fn convert_style(ls: &LayoutStyle) -> taffy::style::Style {
    let mut style = taffy::style::Style::default();
    style.display = Display::Flex;
    // taffy 0.15 defaults to `Position::Static` (CSS); 0.14 defaulted to
    // `Relative`. Every node must stay a containing block, or absolutely
    // positioned layers (stack children, `offset`) resolve their percentage
    // sizes and insets against the root viewport instead of their parent.
    style.position = Position::Relative;

    style.flex_direction = match ls.direction {
        FlexDirection::Row => TaffyFlexDirection::Row,
        FlexDirection::Column => TaffyFlexDirection::Column,
    };

    style.size.width = convert_dimension(ls.width);
    style.size.height = convert_dimension(ls.height);
    style.min_size.width = convert_length_percentage_auto(ls.min_width);
    style.min_size.height = convert_length_percentage_auto(ls.min_height);
    style.max_size.width = convert_length_percentage_auto(ls.max_width);
    style.max_size.height = convert_length_percentage_auto(ls.max_height);

    style.flex_grow = ls.flex_grow;
    style.flex_shrink = ls.flex_shrink;

    style.gap.width = LengthPercentage::length(ls.gap_col);
    style.gap.height = LengthPercentage::length(ls.gap_row);

    style.padding = TaffyRect {
        left: LengthPercentage::length(ls.padding_left),
        right: LengthPercentage::length(ls.padding_right),
        top: LengthPercentage::length(ls.padding_top),
        bottom: LengthPercentage::length(ls.padding_bottom),
    };

    if let Some(align) = ls.align_items {
        style.align_items = match align {
            AlignItems::Start => TaffyAlignItems::START,
            AlignItems::End => TaffyAlignItems::END,
            AlignItems::Center => TaffyAlignItems::CENTER,
            AlignItems::Stretch => TaffyAlignItems::STRETCH,
        };
    }

    if let Some(justify) = ls.justify_content {
        style.justify_content = match justify {
            JustifyContent::Start => TaffyJustifyContent::START,
            JustifyContent::End => TaffyJustifyContent::END,
            JustifyContent::Center => TaffyJustifyContent::CENTER,
            JustifyContent::SpaceBetween => TaffyJustifyContent::SPACE_BETWEEN,
            JustifyContent::SpaceAround => TaffyJustifyContent::SPACE_AROUND,
            JustifyContent::SpaceEvenly => TaffyJustifyContent::SPACE_EVENLY,
        };
    }

    style
}

/// Measures leaf intrinsic content dimensions.
/// The widest run of `line` that `wrap` will not break (#391): the whole line for
/// `NoWrap`, the widest grapheme for `CharWrap`, the widest space-separated word for
/// `WordWrap`. Saturates at `u16::MAX`.
fn unbreakable_width(line: &str, wrap: WrapMode) -> u16 {
    let w = match wrap {
        WrapMode::NoWrap => display_width(line),
        WrapMode::CharWrap => line
            .graphemes(true)
            .map(display_width)
            .max()
            .unwrap_or(0),
        WrapMode::WordWrap => line
            .split(' ')
            .map(display_width)
            .max()
            .unwrap_or(0),
    };
    u16::try_from(w).unwrap_or(u16::MAX)
}

fn measure_leaf(
    kind: &NodeKind,
    known_dimensions: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
) -> Size<f32> {
    if let (Some(w), Some(h)) = (known_dimensions.width, known_dimensions.height) {
        return Size {
            width: w,
            height: h,
        };
    }

    match kind {
        NodeKind::Text { text, wrap, .. } => {
            // Min-content is the widest unbreakable run (#391), not the unwrapped line.
            let min_content = (available_space.width == AvailableSpace::MinContent)
                .then(|| text.split('\n').map(|l| unbreakable_width(l, *wrap)).max())
                .flatten();
            let max_w = match (available_space.width, min_content) {
                (AvailableSpace::Definite(w), _) => w.max(1.0) as u16,
                (_, Some(m)) => m.max(1),
                _ => 1000,
            };

            let lines = wrap_text(text, *wrap, max_w);
            let mut width: f32 = 0.0;
            for line in &lines {
                let w = display_width(&line[..]) as f32;
                if w > width {
                    width = w;
                }
            }
            if let Some(m) = min_content {
                width = f32::from(m);
            }
            let height = lines.len() as f32;

            Size {
                width: known_dimensions.width.unwrap_or(width),
                height: known_dimensions.height.unwrap_or(height),
            }
        }
        NodeKind::RichText { text, wrap } => {
            // As for plain text (#391). Spans are joined per line, because a word can
            // continue across a style change.
            let min_content = (available_space.width == AvailableSpace::MinContent)
                .then(|| {
                    text.lines
                        .iter()
                        .map(|line| {
                            let plain: String =
                                line.spans.iter().map(|s| s.text.as_str()).collect();
                            unbreakable_width(&plain, *wrap)
                        })
                        .max()
                })
                .flatten();
            let max_w = match (available_space.width, min_content) {
                (AvailableSpace::Definite(w), _) => w.max(1.0) as u16,
                (_, Some(m)) => m.max(1),
                _ => 1000,
            };

            let lines = wrap_rich_text(text, *wrap, max_w);
            let mut width: f32 = 0.0;
            for line in &lines {
                let w = line.display_width() as f32;
                if w > width {
                    width = w;
                }
            }
            if let Some(m) = min_content {
                width = f32::from(m);
            }
            let height = lines.len() as f32;

            Size {
                width: known_dimensions.width.unwrap_or(width),
                height: known_dimensions.height.unwrap_or(height),
            }
        }
        NodeKind::Rule { title, .. } => {
            let title_w = title
                .as_ref()
                .map(|t| display_width(t.as_str()) as f32 + 6.0)
                .unwrap_or(4.0);
            Size {
                width: known_dimensions.width.unwrap_or(title_w),
                height: known_dimensions.height.unwrap_or(1.0),
            }
        }
        NodeKind::Rail { .. } => Size {
            width: known_dimensions.width.unwrap_or(2.0),
            height: known_dimensions.height.unwrap_or(1.0),
        },
        NodeKind::Spinner {
            frames,
            frame_index,
            label,
            ..
        } => {
            let frame = if !frames.is_empty() {
                &frames[*frame_index % frames.len()]
            } else {
                " "
            };
            let frame_w = display_width(frame) as f32;
            let total_w = match label {
                Some(lbl) => frame_w + 1.0 + (display_width(&lbl[..]) as f32),
                None => frame_w,
            };
            Size {
                width: known_dimensions.width.unwrap_or(total_w),
                height: known_dimensions.height.unwrap_or(1.0),
            }
        }
        NodeKind::TextInput {
            value, placeholder, ..
        } => {
            // The editor's width contract (`TextInputState` docs, issue #252), so the
            // box is exactly as wide as the cells the painter will place.
            let val_w = value
                .graphemes(true)
                .map(crate::input::editor_cell_width)
                .sum::<usize>() as f32;
            let ph_w = placeholder
                .as_ref()
                .map(|p| display_width(&p[..]) as f32)
                .unwrap_or(0.0);
            let content_w = val_w.max(ph_w) + 1.0; // cursor extra cell
            Size {
                width: known_dimensions.width.unwrap_or(content_w.max(10.0)),
                height: known_dimensions.height.unwrap_or(1.0),
            }
        }
        NodeKind::Border { .. } => Size {
            width: known_dimensions.width.unwrap_or(2.0),
            height: known_dimensions.height.unwrap_or(2.0),
        },
        NodeKind::Stack | NodeKind::Dim => Size {
            width: known_dimensions.width.unwrap_or(0.0),
            height: known_dimensions.height.unwrap_or(0.0),
        },
        NodeKind::Viewport { .. } => Size {
            width: known_dimensions.width.unwrap_or(0.0),
            height: known_dimensions.height.unwrap_or(0.0),
        },
        NodeKind::Raster { surface } => Size {
            width: known_dimensions.width.unwrap_or(surface.width as f32),
            height: known_dimensions.height.unwrap_or(surface.height as f32),
        },
        NodeKind::Canvas { .. } => Size {
            // The paint callback never runs during layout (issue #43): size comes
            // from constraints, not content, so there is no feedback loop. An
            // unconstrained canvas collapses to 0, like Stack/Dim/Viewport.
            width: known_dimensions.width.unwrap_or(0.0),
            height: known_dimensions.height.unwrap_or(0.0),
        },
        NodeKind::Box { border, .. } => {
            let min_s = if border.is_some() { 2.0 } else { 0.0 };
            Size {
                width: known_dimensions.width.unwrap_or(min_s),
                height: known_dimensions.height.unwrap_or(min_s),
            }
        }
    }
}

/// Recursively registers nodes into the Taffy tree.
fn build_taffy_tree(
    taffy: &mut TaffyTree<NodeKind>,
    node: &Node,
) -> Result<NodeId, taffy::TaffyError> {
    let mut child_ids = Vec::with_capacity(node.children.len());
    for child in &node.children {
        let cid = build_taffy_tree(taffy, child)?;
        child_ids.push(cid);
    }

    let is_stack = matches!(node.kind, NodeKind::Stack);
    let is_viewport = matches!(node.kind, NodeKind::Viewport { .. });
    let style = convert_style(&node.layout_style);
    let id = if child_ids.is_empty() {
        taffy.new_leaf_with_context(style, node.kind.clone())?
    } else {
        taffy.new_with_children(style, &child_ids)?
    };

    for (i, cid) in child_ids.iter().enumerate() {
        let child_abs = node
            .children
            .get(i)
            .map(|c| c.layout_style.absolute)
            .unwrap_or(false);

        if is_stack || child_abs {
            // Stack children fill the content box; explicitly positioned layers
            // are out of flow at the content origin (the painter applies their
            // signed offset, so off-screen/negative placement still clips).
            let mut cs = taffy.style(*cid)?.clone();
            cs.position = Position::Absolute;
            cs.inset = TaffyRect {
                left: LengthPercentageAuto::length(0.0),
                right: LengthPercentageAuto::length(0.0),
                top: LengthPercentageAuto::length(0.0),
                bottom: LengthPercentageAuto::length(0.0),
            };
            taffy.set_style(*cid, cs)?;
        }

        if is_viewport {
            // The world may be larger than the camera; it must not shrink.
            let mut cs = taffy.style(*cid)?.clone();
            cs.flex_shrink = 0.0;
            taffy.set_style(*cid, cs)?;
        }
    }

    Ok(id)
}

/// Recursively copies computed layout coordinates from Taffy to Node tree.
fn copy_layout_results(
    taffy: &TaffyTree<NodeKind>,
    node_id: NodeId,
    node: &mut Node,
    parent_x: u16,
    parent_y: u16,
) -> Result<(), taffy::TaffyError> {
    let layout = taffy.layout(node_id)?;

    let x = parent_x.saturating_add(layout.location.x.round().max(0.0) as u16);
    let y = parent_y.saturating_add(layout.location.y.round().max(0.0) as u16);
    let width = layout.size.width.round().max(0.0) as u16;
    let height = layout.size.height.round().max(0.0) as u16;

    node.computed_rect = Rect::new(x, y, width, height);

    let child_ids = taffy.children(node_id)?;
    for (i, child) in node.children.iter_mut().enumerate() {
        if i < child_ids.len() {
            copy_layout_results(taffy, child_ids[i], child, x, y)?;
        }
    }

    Ok(())
}

/// Computes integer cell layouts for the entire UI tree given available width and height.
pub fn compute_layout(
    root: &mut Node,
    available_width: u16,
    available_height: u16,
) -> Result<Rect, String> {
    #[cfg(test)]
    LAYOUT_PASSES.with(|n| n.set(n.get() + 1));
    let mut taffy = TaffyTree::new();
    let root_id = build_taffy_tree(&mut taffy, root).map_err(|e| format!("{:?}", e))?;

    let available_space = Size {
        width: AvailableSpace::Definite(available_width as f32),
        height: if available_height > 0 {
            AvailableSpace::Definite(available_height as f32)
        } else {
            AvailableSpace::MinContent
        },
    };

    taffy
        .compute_layout_with_measure(
            root_id,
            available_space,
            |inputs, _node_id, context, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |known_dimensions, available_space| {
                        if let Some(kind) = context {
                            measure_leaf(kind, known_dimensions, available_space)
                        } else {
                            Size::ZERO
                        }
                    },
                )
            },
        )
        .map_err(|e| format!("{:?}", e))?;

    copy_layout_results(&taffy, root_id, root, 0, 0).map_err(|e| format!("{:?}", e))?;

    Ok(root.computed_rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::Style;

    #[test]
    fn test_text_wrapping() {
        let text = "The quick brown fox jumps over the lazy dog";
        let wrapped = wrap_text(text, WrapMode::WordWrap, 15);
        assert!(wrapped.len() >= 3);
        for line in &wrapped {
            assert!(display_width(&line[..]) <= 15);
        }
    }

    /// Absolutely positioned layers resolve against their parent, not the
    /// viewport, even when the parent is shorter than the viewport and sits
    /// below a sibling. taffy 0.15 made `Static` the default `position`;
    /// `convert_style` must keep every node a containing block.
    #[test]
    fn absolute_layers_resolve_against_their_parent_not_the_viewport() {
        let mut root = Node::col()
            .child(Node::text("head", Style::default()).height(2.0))
            .child(
                Node::col()
                    .width(12.0)
                    .child(Node::text("body", Style::default()).height(4.0))
                    .child(
                        Node::text("layer", Style::default())
                            .percent_width(100.0)
                            .percent_height(100.0)
                            .offset(0.0, 0.0),
                    ),
            )
            .child(
                Node::stack()
                    .height(3.0)
                    .child(Node::text("under", Style::default()))
                    .child(Node::text("over", Style::default()).percent_height(100.0)),
            );
        compute_layout(&mut root, 20, 24).unwrap();

        let panel = &root.children[1];
        assert_eq!((panel.computed_rect.y, panel.computed_rect.height), (2, 4));
        let layer = &panel.children[1].computed_rect;
        assert_eq!((layer.x, layer.y, layer.width, layer.height), (0, 2, 12, 4));

        let stack = &root.children[2];
        assert_eq!((stack.computed_rect.y, stack.computed_rect.height), (6, 3));
        for child in &stack.children {
            assert_eq!((child.computed_rect.y, child.computed_rect.height), (6, 3));
        }
    }

    #[test]
    fn test_row_layout_flex() {
        let mut row = Node::row()
            .width(80.0)
            .height(1.0)
            .child(Node::text("Left", Style::default()).flex_grow(1.0))
            .child(Node::text("Right", Style::default()).flex_grow(1.0));

        let rect = compute_layout(&mut row, 80, 24).unwrap();
        assert_eq!(rect.width, 80);
        assert_eq!(rect.height, 1);

        assert_eq!(row.children[0].computed_rect.width, 40);
        assert_eq!(row.children[1].computed_rect.width, 40);
        assert_eq!(row.children[1].computed_rect.x, 40);
    }

    #[test]
    fn test_col_layout_with_gap() {
        let mut col = Node::col()
            .width(40.0)
            .gap(1.0)
            .child(Node::text("Line 1", Style::default()).height(1.0))
            .child(Node::text("Line 2", Style::default()).height(1.0));

        compute_layout(&mut col, 80, 24).unwrap();

        assert_eq!(col.children[0].computed_rect.y, 0);
        assert_eq!(col.children[0].computed_rect.height, 1);
        // Line 1 height is 1, gap is 1 -> Line 2 starts at y = 2
        assert_eq!(col.children[1].computed_rect.y, 2);
    }

    /// Regression: layout must budget the columns the painter actually advances,
    /// not `unicode-width`'s ligature-aware whole-string width. Arabic lam-alef
    /// (`لا`) and ZWJ-joined Hebrew collapse to one glyph for whole-string
    /// `UnicodeWidthStr::width` (width 1), but the painter lays one cell per
    /// grapheme cluster (2 columns), so the whole-string measure made the text
    /// node's rect too narrow and clipped the following sibling (#351). Every
    /// layout measure now shares `text::display_width`, the painted-column count.
    #[test]
    fn issue_351_layout_measures_painted_width_for_joined_scripts() {
        // لا| : lam-alef paints 2 cells + '|' (1) = 3 columns, not the ligature 2.
        assert_eq!(unbreakable_width("\u{644}\u{627}|", WrapMode::NoWrap), 3);
        assert_eq!(unbreakable_width("\u{644}\u{627}|", WrapMode::WordWrap), 3);
        // CharWrap min-content is the widest single grapheme cluster (1 here).
        assert_eq!(unbreakable_width("\u{644}\u{627}|", WrapMode::CharWrap), 1);
        // alef-ZWJ-lamed| : (1) + (1) + '|' (1) = 3 columns, not the joined 2.
        assert_eq!(unbreakable_width("\u{5D0}\u{200D}\u{5DC}|", WrapMode::NoWrap), 3);
        // The common ASCII / CJK paths are unchanged by the shared measure.
        assert_eq!(unbreakable_width("hello", WrapMode::NoWrap), 5);
        assert_eq!(unbreakable_width("日本", WrapMode::NoWrap), 4);
    }
}

#[cfg(test)]
mod additional_tests {
    use super::*;
    use crate::node::{Dimension, Node};

    #[test]
    fn test_percentage_semantics() {
        let mut n1 = Node::col();
        n1.layout_style.width = Dimension::Length(80.0);
        n1.layout_style.height = Dimension::Length(100.0);

        let mut child1 = Node::col();
        child1.layout_style.width = Dimension::Percent(50.0);
        child1.layout_style.height = Dimension::Percent(100.0);
        child1.layout_style.flex_shrink = 0.0;
        n1.add_child(child1.clone());

        let mut child2 = Node::col();
        child2.layout_style.width = Dimension::Percent(25.0);
        child2.layout_style.height = Dimension::Percent(50.0);
        child2.layout_style.flex_shrink = 0.0;
        n1.add_child(child2.clone());

        let _ = compute_layout(&mut n1, 80, 100);

        let c1_rect = n1.children[0].computed_rect;
        assert_eq!(c1_rect.width, 40);
        assert_eq!(c1_rect.height, 100);

        let c2_rect = n1.children[1].computed_rect;
        assert_eq!(c2_rect.width, 20);
        assert_eq!(c2_rect.height, 50);
    }
}
