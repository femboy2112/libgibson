use crate::cell::{Color, Line, RichText, Style};
use crate::surface::{BorderType, Rect, Surface};
use std::sync::Arc;

/// Flex direction for layout containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum FlexDirection {
    #[default]
    Column,
    Row,
}

/// Alignment along the cross axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AlignItems {
    Start,
    End,
    Center,
    Stretch,
}

/// Justification along the main axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum JustifyContent {
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// Layout dimension constraints.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub enum Dimension {
    #[default]
    Auto,
    Length(f32),
    Percent(f32),
}

/// Flexbox layout attributes for a node.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutStyle {
    pub direction: FlexDirection,
    pub width: Dimension,
    pub height: Dimension,
    pub min_width: Dimension,
    pub min_height: Dimension,
    pub max_width: Dimension,
    pub max_height: Dimension,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub gap_row: f32,
    pub gap_col: f32,
    pub padding_top: f32,
    pub padding_bottom: f32,
    pub padding_left: f32,
    pub padding_right: f32,
    pub align_items: Option<AlignItems>,
    pub justify_content: Option<JustifyContent>,
    /// When true this node is taken out of flow and positioned relative to its
    /// parent's content origin by `(offset_x, offset_y)`. Signed offsets allow
    /// off-screen placement; painting clips to the parent. Siblings never
    /// reflow when the offset changes.
    pub absolute: bool,
    pub offset_x: f32,
    pub offset_y: f32,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            direction: FlexDirection::Column,
            width: Dimension::Auto,
            height: Dimension::Auto,
            min_width: Dimension::Auto,
            min_height: Dimension::Auto,
            max_width: Dimension::Auto,
            max_height: Dimension::Auto,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            gap_row: 0.0,
            gap_col: 0.0,
            padding_top: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            padding_right: 0.0,
            align_items: None,
            justify_content: None,
            absolute: false,
            offset_x: 0.0,
            offset_y: 0.0,
        }
    }
}

/// How text wraps when exceeding container bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum WrapMode {
    #[default]
    NoWrap,
    CharWrap,
    WordWrap,
}

/// Default standard spinner frame animation sets.
pub const SPINNER_BRAILLE: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
pub const SPINNER_DOTS: &[&str] = &[".  ", ".. ", "...", " ..", "  .", "   "];

/// Specific component visual and behavioral variant.
///
/// A deferred, size-aware paint callback for [`NodeKind::Canvas`] (issue #43).
/// Held behind an `Arc` so cloning a node never duplicates the closure, and
/// wrapped in a newtype so `NodeKind` keeps its `Debug`/`Clone` derives.
#[derive(Clone)]
pub struct CanvasPaint(pub Arc<dyn Fn(Rect) -> Surface + Send + Sync>);

impl std::fmt::Debug for CanvasPaint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CanvasPaint(..)")
    }
}

/// `#[non_exhaustive]`: this is the primary extension point for new component
/// kinds, so downstream `match`es must include a `_` arm; adding a variant here is
/// then a non-breaking `0.1.z` change rather than a `0.y` bump.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum NodeKind {
    Box {
        border: Option<BorderType>,
        border_style: Style,
        background: Option<Color>,
    },
    Text {
        text: String,
        style: Style,
        wrap: WrapMode,
    },
    RichText {
        text: RichText,
        wrap: WrapMode,
    },
    Rule {
        title: Option<String>,
        style: Style,
        title_style: Style,
    },
    Rail {
        style: Style,
    },
    Border {
        border_type: BorderType,
        style: Style,
        title: Option<String>,
        title_style: Style,
        /// Optional background fill for the whole panel rect (used by floating
        /// panels/modals so the layer beneath is hidden). `Color::Reset` fills
        /// with the terminal default background.
        background: Option<Color>,
    },
    Spinner {
        frames: Vec<String>,
        frame_index: usize,
        style: Style,
        label: Option<String>,
        label_style: Style,
    },
    TextInput {
        value: String,
        cursor_grapheme: usize,
        placeholder: Option<String>,
        style: Style,
        placeholder_style: Style,
        cursor_style: Style,
        scroll_offset: usize,
    },
    /// Overlapping layer container. Children are laid out into the same content
    /// box (z-order = child order) and composited with explicit transparency.
    Stack,
    /// A dim veil over its rectangle. Applied in-place on an opaque surface, or
    /// as a style-only layer when painted into a transparent scratch surface.
    Dim,
    /// A clipped camera: its single child is translated by `(offset_x, offset_y)`
    /// (in cells) and clipped to this node's rectangle. Pair with
    /// [`crate::ViewportState`] for scrolling.
    Viewport {
        offset_x: i32,
        offset_y: i32,
    },
    /// An already-rendered raster surface composited at this node's rectangle.
    /// Held behind an `Arc` so cloning a node never duplicates the buffer.
    Raster {
        surface: Arc<Surface>,
    },
    /// A custom surface painted **after layout resolves** (issue #43): the
    /// callback receives this node's final cell rectangle (local `0,0` origin)
    /// and returns a `Surface` composited at the node's rect and clipped to the
    /// visible area. The size comes from ordinary layout constraints, not from
    /// the callback, so there is no layout↔paint feedback loop. Construct with
    /// [`Node::canvas`].
    Canvas {
        paint: CanvasPaint,
    },
}

/// A full-resolution straight-alpha image source carried on a lowered node, next
/// to the fitted cells the fallback path paints (v0.9 kitty graphics route,
/// `docs/design/v0.9-kitty-graphics-route.md` section 12). Set only by
/// [`crate::ui::element::pixel_image`]'s lowering; `None` on every other node.
///
/// Like [`Node::tag`] it is **pure data: it never affects layout or paint**, so a
/// build without a pixel-capable terminal is byte-identical to the cell path. The
/// terminal adapter reads it on the lowered frame to decide, per box, whether to
/// paint kitty placeholder cells (pixels) or leave the fitted cells (fallback);
/// `cols`/`rows` are the box the fallback reserved, so the two share one layout.
/// A consumer-owned, author-declared identity for a pixel-image body across frames
/// (kitty living-stage seam, `femboy2112/libgibson#146`). A `u32` because the whole
/// image-id space (cache ids, APC ids, the plan's `BTreeMap`s) is a 24-bit `u32` already.
///
/// On the hot path the renderer may treat a resident, unchanged key as identity and skip
/// re-hashing and the full byte-compare of the source raster, on the author's promise that
/// the same key always carries the same pixels (a debug build asserts the promise held).
/// Keyless callers (`None` on [`PixelSource`]) keep the content-hash identity of the image
/// cache, which already makes a resize a cache hit, so the key is a performance optimization,
/// not a correctness requirement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImageKey(pub u32);

/// How an approved body is fitted into the measured physical rectangle (kitty living-stage
/// seam, `femboy2112/libgibson#146`). The renderer owns the placement math; this is the
/// author's declared intent, never guessed from the pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
#[non_exhaustive]
pub enum FitIntent {
    /// Uniform scale, whole body visible, no crop — the avatar default.
    #[default]
    Contain,
    /// Uniform scale that fills the rectangle, cropping the overflow.
    Cover,
    /// A tight upper-body / portrait crop around `focus`, in normalized source space
    /// `(x, y)` in `[0.0, 1.0]`, `(0.0, 0.0)` = top-left — resolution-independent.
    PortraitCrop { focus: (f32, f32) },
}

/// The resolved stage context a keyed show-through body needs to be baked into an **opaque**
/// image that shows the stage through its transparent pixels *per pixel* (kitty living-stage
/// seam, `femboy2112/libgibson#146`, route C — the default passthrough contract: a transparent
/// pixel is *air*, so the background comes through perfectly per pixel, and translucency stays a
/// separate opt-in effect).
///
/// The presentation driver attaches this to a `show_through` body **after it has laid the frame
/// out**, so it carries the two facts the pre-layout terminal adapter cannot derive itself: the
/// stage's own opaque RGB underlay, and the body's resolved absolute top-left in cells. The
/// adapter already measures `cell_px` each frame, so with these two it samples the underlay across
/// the body's whole reserved box, contain-fits the master over that shimmer and uploads a full-box
/// opaque image — continuous with the half-block pane, no per-cell inheritance, no added banding,
/// and no black margin or letterbox. `None` (a hand-built node, or a body the driver never
/// resolved) keeps the per-cell show-through fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct StageBake {
    /// The stage's composed RGB raster for this frame, below semantic foreground and at
    /// half-block resolution (`width = viewport columns`, `height = 2 * viewport rows`).
    /// Sampling these pixels phase-aligns show-through with the adjacent raster cells.
    pub underlay: Arc<crate::raster::RgbRaster>,
    /// The body box's resolved absolute top-left in cells, from the driver's own layout. The box's
    /// underlay footprint starts at `(x, 2 * y)` in underlay pixels and spans the whole reserved
    /// box (`cols` across, `2 * rows` down).
    pub origin_cells: (u16, u16),
    /// Absolute clip recorded by the driver, or `None` for low-level manual attachment.
    pub visible_cells: Option<Rect>,
    pub(crate) native: Option<Arc<crate::stage::NativeBackdrop>>,
}

impl StageBake {
    /// Attach a resolved half-block backdrop to a low-level body with a known cell origin.
    pub fn new(underlay: Arc<crate::raster::RgbRaster>, origin_cells: (u16, u16)) -> Self {
        Self {
            underlay,
            origin_cells,
            visible_cells: None,
            native: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PixelSource {
    /// The caller's straight-alpha source, shared so cloning a node is cheap.
    pub raster: Arc<crate::raster::RgbaRaster>,
    /// The fallback box width in cells (the pixel placement uses the same box).
    pub cols: u16,
    /// The fallback box height in cells.
    pub rows: u16,
    /// The fitted cell children the cell path lowered: the fallback rendering the adapter
    /// restores when this frame's route is not pixels. Kept here (not just as the node's live
    /// children) so the decision is re-derived every frame — a terminal may render the same
    /// persistent tree many times and the route can change (a colour-depth drop, say), and the
    /// adapter must be able to swap back to cells (design section 9 rule 2) without the source
    /// tree being recompiled.
    pub fallback: Vec<Node>,
    /// Consumer-declared identity for this body across frames, or `None` for a keyless
    /// caller (content-hash identity). See [`ImageKey`].
    pub key: Option<ImageKey>,
    /// How the body is fitted into the measured physical rectangle. See [`FitIntent`].
    pub fit: FitIntent,
    /// Show-through compositing for the pixel box (kitty living-stage seam,
    /// `femboy2112/libgibson#146`). `false` (the default) is **exactly** today's behaviour: the
    /// placeholder cells carry no background, so a straight-alpha body composites over the
    /// terminal's own default (which is black on a bare terminal). `true` makes the adapter emit
    /// the fitted block as keep-dest-bg placeholder cells and place only that block (no reserved-box
    /// fill, no letterbox), so the body composites over whatever the stage already painted under
    /// each cell — the per-cell underlay (e.g. a shimmer) shows through the body's transparent
    /// regions and the aspect-fit margins instead of a flat colour, which is what cures the
    /// black/flat-box defect. It affects only the pixel route; the cell (non-pixel) fallback is
    /// unchanged either way. Set by [`Element::show_through`](crate::ui::Element::show_through) on a
    /// keyed pixel image.
    pub show_through: bool,
    /// The driver-resolved stage context for an **opaque per-pixel passthrough bake** (seam
    /// #146 route C). `Some` only on a `show_through` body the presentation driver laid out this
    /// frame; the terminal adapter then contain-fits the straight-alpha master over the real stage
    /// underlay across the body's whole reserved box and uploads a full-box opaque image, so the
    /// background shows through transparent pixels and the aspect-fit margins perfectly and
    /// continuously with the pane. `None` keeps the per-cell show-through fallback.
    /// Inert for layout and paint, like the rest of [`PixelSource`]. See [`StageBake`].
    pub stage_bake: Option<StageBake>,
}

/// How an element's cell background is produced when it is painted.
///
/// This is the generic, render-target-independent "background/ink compositing"
/// intent (seam #146 follow-on). It is distinct from a concrete background
/// *colour*: it decides whether an element paints its own opaque background at
/// all, or composites its ink over whatever layer is beneath it.
///
/// `Inherit` is a **semantic** intent, not a terminal escape: it is NOT
/// [`Color::Reset`] / SGR 49 (terminal default). On every cell-based adapter it
/// is realized by the compositor's `keep_bg` resolution (honest from truecolor
/// down to mono); a future per-pixel renderer may realize the same intent as true
/// alpha without any authoring change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackgroundIntent {
    /// Paint the element's own background: a box fills with its `background`
    /// colour, a text run carries its style `bg`. Today's behaviour, and the
    /// default, so existing output is byte-identical.
    #[default]
    Paint,
    /// Paint no opaque cell background; composite the element's glyph + foreground
    /// over whatever is already beneath it. A text run becomes `keep_bg` ink; a box
    /// becomes NO PAINT (it lays no cell at all, rather than a rectangle of
    /// inherited-background spaces that would overwrite the glyphs below).
    Inherit,
}

/// A node in the declarative UI render tree.
#[derive(Debug, Clone)]
pub struct Node {
    pub kind: NodeKind,
    pub layout_style: LayoutStyle,
    pub children: Vec<Node>,
    /// Computed layout rectangle after layout pass.
    pub computed_rect: Rect,
    /// Already-realized, ordered surface operations. Empty uses the ordinary
    /// paint path. No clocks, application state, or layout changes live here.
    pub surface_fx: Vec<crate::surface_fx::SurfaceFx>,
    /// Semantic hit-target identity carried from lowering into the painted tree
    /// (issue #127 / Law L2). `Some(i)` indexes `Compiled::targets`: this node is
    /// an eligible pointer target whose `TargetSpec` holds its key, modal and
    /// disabled state. `None` — the overwhelming majority of nodes — is inert
    /// chrome. A pure data field: it never affects layout or paint, and it rides
    /// through `Clone`/transform/wrap so the painted rect and the semantic key
    /// finally meet in one place (`Compiled::hit_map`).
    pub tag: Option<u32>,
    /// A pixel-image source kept beside this node's fitted cells, for the terminal
    /// adapter to route to kitty pixels or leave as the cell fallback. `None` for
    /// the overwhelming majority of nodes. Pure data: never affects layout or
    /// paint, and rides through `Clone`/transform/wrap like [`Self::tag`]. See
    /// [`PixelSource`].
    pub pixel_source: Option<PixelSource>,
    /// Whether this node paints its own opaque background or composites its ink
    /// over the layer beneath it. Pure data: rides through `Clone`/transform/wrap
    /// like [`Self::tag`]; affects paint only, never layout. Defaults to
    /// [`BackgroundIntent::Paint`] so unmarked nodes render exactly as before.
    pub background_intent: BackgroundIntent,
}

impl Node {
    pub fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            layout_style: LayoutStyle::default(),
            children: Vec::new(),
            computed_rect: Rect::default(),
            surface_fx: Vec::new(),
            tag: None,
            pixel_source: None,
            background_intent: BackgroundIntent::Paint,
        }
    }

    /// Creates a column flex box.
    pub fn col() -> Self {
        let mut n = Self::new(NodeKind::Box {
            border: None,
            border_style: Style::default(),
            background: None,
        });
        n.layout_style.direction = FlexDirection::Column;
        n
    }

    /// Appends post-processing to this node's ordinary painted subtree.
    ///
    /// Layout is identical. Only nodes with a nonempty chain allocate an entity
    /// scratch surface. Removing the chain reveals the original rendering.
    pub fn post_process(
        mut self,
        effects: impl IntoIterator<Item = crate::surface_fx::SurfaceFx>,
    ) -> Self {
        self.surface_fx.extend(effects);
        self
    }

    /// Creates a row flex box.
    pub fn row() -> Self {
        let mut n = Self::new(NodeKind::Box {
            border: None,
            border_style: Style::default(),
            background: None,
        });
        n.layout_style.direction = FlexDirection::Row;
        n
    }

    /// Creates an overlapping-layer container.
    ///
    /// Children occupy the same content box; z-order is child order (later
    /// children paint on top). Composite transparency means a child only covers
    /// the cells it actually paints. Give the stack an explicit size, percent
    /// size, or flex sizing — it sizes to its largest child otherwise.
    pub fn stack() -> Self {
        Self::new(NodeKind::Stack)
    }

    /// Creates a dim veil over the node's rectangle.
    pub fn dim() -> Self {
        Self::new(NodeKind::Dim)
    }

    /// Creates a clipped camera viewport. Its single child is translated by
    /// `(offset_x, offset_y)` cells and clipped to the viewport rectangle.
    pub fn viewport(offset_x: i32, offset_y: i32) -> Self {
        Self::new(NodeKind::Viewport { offset_x, offset_y })
    }

    /// Creates a raster node from a shared surface (cheap to clone).
    ///
    /// The node defaults to the surface's own cell dimensions so a raster is
    /// visible without the caller having to repeat its size; callers may still
    /// override width/height for scaling or clipping.
    ///
    /// Note (issue #48 E-05): the preset `Dimension::Length` **overrides flex
    /// allocation**. A full-width raster placed next to a fixed-width sibling in a
    /// [`Node::row`] takes its own width and can push the sibling off-screen with
    /// no warning. To make a raster elastic, give it an explicit `.width(...)` /
    /// `.percent_width(...)` (e.g. paint the canvas at `total - panel_width`
    /// before wrapping it) so the layout engine allocates the remaining space.
    pub fn surface(surface: Arc<Surface>) -> Self {
        let (w, h) = (surface.width as f32, surface.height as f32);
        let mut node = Self::new(NodeKind::Raster { surface });
        node.layout_style.width = Dimension::Length(w);
        node.layout_style.height = Dimension::Length(h);
        node
    }

    /// Creates a raster node owning a surface.
    pub fn raster(surface: Surface) -> Self {
        Self::surface(Arc::new(surface))
    }

    /// Creates a **size-aware deferred canvas** node (issue #43): unlike
    /// [`Node::surface`], which needs a pre-built surface at a size guessed
    /// *before* layout, `paint` is invoked *after* layout with this node's
    /// resolved cell rectangle (local `0,0` origin), so it builds its surface at
    /// exactly the size the layout engine assigned. The returned surface is
    /// composited and clipped like a raster and does **not** affect layout —
    /// there is no layout↔paint feedback loop. Size it with the ordinary layout
    /// builders (`.flex_grow(..)`, `.width(..)`, `.percent_width(..)`, …); an
    /// unsized canvas collapses to zero like any other leaf.
    pub fn canvas(paint: impl Fn(Rect) -> Surface + Send + Sync + 'static) -> Self {
        Self::new(NodeKind::Canvas {
            paint: CanvasPaint(Arc::new(paint)),
        })
    }

    /// Positions this node absolutely inside its parent by `(x, y)` cells.
    ///
    /// The node is removed from flow, so moving it never reflows siblings.
    /// Negative offsets (partly/fully off-screen) clip at the parent bounds.
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.layout_style.absolute = true;
        self.layout_style.offset_x = x;
        self.layout_style.offset_y = y;
        self
    }

    /// Creates a text node.
    pub fn text(content: impl Into<String>, style: Style) -> Self {
        Self::new(NodeKind::Text {
            text: content.into(),
            style,
            wrap: WrapMode::NoWrap,
        })
    }

    /// Creates a wrapped text node.
    pub fn text_wrapped(content: impl Into<String>, style: Style, wrap: WrapMode) -> Self {
        Self::new(NodeKind::Text {
            text: content.into(),
            style,
            wrap,
        })
    }

    /// Creates a spinner node.
    pub fn spinner(frame_index: usize, style: Style, label: Option<&str>) -> Self {
        let frames = SPINNER_BRAILLE.iter().map(|&s| s.to_string()).collect();
        Self::new(NodeKind::Spinner {
            frames,
            frame_index,
            style,
            label: label.map(|s| s.to_string()),
            label_style: Style::default(),
        })
    }

    /// Creates a text input node.
    ///
    /// `value` may be any string — including one that never passed through
    /// [`TextInputState`](crate::input::TextInputState). The painter applies the
    /// editor's width contract itself: a grapheme holding a control character,
    /// or of zero display width standing alone, is painted as one `U+FFFD`
    /// cell and a grapheme wider than two cells is laid codepoint by codepoint,
    /// so no control from content reaches the terminal and the cursor column
    /// matches the painted cells.
    pub fn text_input(
        value: impl Into<String>,
        cursor_grapheme: usize,
        placeholder: Option<&str>,
        style: Style,
    ) -> Self {
        Self::new(NodeKind::TextInput {
            value: value.into(),
            cursor_grapheme,
            placeholder: placeholder.map(|s| s.to_string()),
            style,
            placeholder_style: Style::new().dim(),
            cursor_style: Style::new().reverse(),
            scroll_offset: 0,
        })
    }

    /// Sets the horizontal scroll offset, in cells, of a
    /// [text input](Node::text_input).
    ///
    /// This applies **only** to `TextInput` node kinds; calling it on any other
    /// node kind has no effect (it is a silent no-op — the builder returns the
    /// node unchanged).
    pub fn scroll_offset(mut self, offset: usize) -> Self {
        if let NodeKind::TextInput { scroll_offset, .. } = &mut self.kind {
            *scroll_offset = offset;
        }
        self
    }

    /// Creates a rich text node.
    pub fn rich_text(text: impl Into<RichText>) -> Self {
        Self::new(NodeKind::RichText {
            text: text.into(),
            wrap: WrapMode::WordWrap,
        })
    }

    /// Creates a rich text node with explicit wrap mode.
    pub fn rich_text_wrapped(text: impl Into<RichText>, wrap: WrapMode) -> Self {
        Self::new(NodeKind::RichText {
            text: text.into(),
            wrap,
        })
    }

    /// Creates a single-line rich text node.
    pub fn line(line: impl Into<Line>) -> Self {
        Self::rich_text(RichText::from(line.into()))
    }

    /// Creates a horizontal rule separator.
    pub fn rule(title: Option<impl Into<String>>, style: Style) -> Self {
        let mut n = Self::new(NodeKind::Rule {
            title: title.map(|t| t.into()),
            style,
            title_style: style.bold(),
        });
        n.layout_style.height = Dimension::Length(1.0);
        n
    }

    /// Creates an untitled horizontal rule separator.
    ///
    /// Equivalent to [`Node::rule`] with no title, but without the turbofish
    /// that the generic `Option<impl Into<String>>` parameter otherwise forces
    /// at an untitled call site (`Node::rule(None::<String>, style)` — issue
    /// #44). Prefer this for a plain separator; use [`Node::rule`] when a title
    /// is present.
    pub fn separator(style: Style) -> Self {
        Self::rule(None::<String>, style)
    }

    /// Creates a callout rail with a vertical line on the left margin.
    pub fn rail(style: Style) -> Self {
        let mut n = Self::new(NodeKind::Rail { style });
        n.layout_style.direction = FlexDirection::Column;
        n.layout_style.padding_left = 2.0; // 1 col for '│' + 1 col space
        n
    }

    /// Creates a bordered container node.
    pub fn border_box(border_type: BorderType, style: Style) -> Self {
        let mut n = Self::new(NodeKind::Box {
            border: Some(border_type),
            border_style: style,
            background: None,
        });
        n.layout_style.padding_top = 1.0;
        n.layout_style.padding_bottom = 1.0;
        n.layout_style.padding_left = 1.0;
        n.layout_style.padding_right = 1.0;
        n
    }

    /// Creates a titled bordered panel — the primary container for dashboards.
    ///
    /// Unlike [`Node::border_box`], the title is drawn into the top border with a
    /// bold emphasis, and children are inset by one cell of padding.
    ///
    /// The title is only drawn when the panel resolves to at least 5 columns
    /// wide (it needs room for the corners plus a padded label); a narrower
    /// panel renders the border alone, with no title. Above that width an
    /// over-long title is truncated to fit, without an ellipsis.
    pub fn panel(title: impl Into<String>, border_type: BorderType, style: Style) -> Self {
        let mut n = Self::new(NodeKind::Border {
            border_type,
            style,
            title: Some(title.into()),
            title_style: style.bold(),
            background: None,
        });
        n.layout_style.padding_top = 1.0;
        n.layout_style.padding_bottom = 1.0;
        n.layout_style.padding_left = 1.0;
        n.layout_style.padding_right = 1.0;
        n
    }

    // Builder chaining methods

    pub fn width(mut self, width: f32) -> Self {
        self.layout_style.width = Dimension::Length(width);
        self
    }

    pub fn percent_width(mut self, percent: f32) -> Self {
        self.layout_style.width = Dimension::Percent(percent);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.layout_style.height = Dimension::Length(height);
        self
    }

    pub fn percent_height(mut self, percent: f32) -> Self {
        self.layout_style.height = Dimension::Percent(percent);
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.layout_style.min_width = Dimension::Length(width);
        self
    }

    pub fn max_width(mut self, width: f32) -> Self {
        self.layout_style.max_width = Dimension::Length(width);
        self
    }

    pub fn min_height(mut self, height: f32) -> Self {
        self.layout_style.min_height = Dimension::Length(height);
        self
    }

    pub fn max_height(mut self, height: f32) -> Self {
        self.layout_style.max_height = Dimension::Length(height);
        self
    }

    pub fn flex_grow(mut self, grow: f32) -> Self {
        self.layout_style.flex_grow = grow;
        self
    }

    pub fn flex_shrink(mut self, shrink: f32) -> Self {
        self.layout_style.flex_shrink = shrink;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.layout_style.gap_row = gap;
        self.layout_style.gap_col = gap;
        self
    }

    pub fn padding(mut self, p: f32) -> Self {
        self.layout_style.padding_top = p;
        self.layout_style.padding_bottom = p;
        self.layout_style.padding_left = p;
        self.layout_style.padding_right = p;
        self
    }

    pub fn padding_left(mut self, p: f32) -> Self {
        self.layout_style.padding_left = p;
        self
    }

    pub fn padding_right(mut self, p: f32) -> Self {
        self.layout_style.padding_right = p;
        self
    }

    pub fn padding_top(mut self, p: f32) -> Self {
        self.layout_style.padding_top = p;
        self
    }

    pub fn padding_bottom(mut self, p: f32) -> Self {
        self.layout_style.padding_bottom = p;
        self
    }

    pub fn padding_axes(mut self, horizontal: f32, vertical: f32) -> Self {
        self.layout_style.padding_left = horizontal;
        self.layout_style.padding_right = horizontal;
        self.layout_style.padding_top = vertical;
        self.layout_style.padding_bottom = vertical;
        self
    }

    pub fn align_items(mut self, align: AlignItems) -> Self {
        self.layout_style.align_items = Some(align);
        self
    }

    pub fn justify_content(mut self, justify: JustifyContent) -> Self {
        self.layout_style.justify_content = Some(justify);
        self
    }

    /// Sets the background fill color of a box ([`Node::col`] / [`Node::row`] /
    /// [`Node::border_box`]) or a titled [`Node::panel`].
    ///
    /// This applies **only** to `Box` and `Border` node kinds; calling it on any
    /// other node kind (for example a [`Node::text`]) has no effect — it is a
    /// silent no-op that returns the node unchanged. To give text a background,
    /// set it on the text's [`Style`], or wrap the text in a `Node::col` /
    /// `Node::row` that carries the background.
    pub fn background(mut self, bg: Color) -> Self {
        match &mut self.kind {
            NodeKind::Box {
                ref mut background, ..
            } => *background = Some(bg),
            NodeKind::Border {
                ref mut background, ..
            } => *background = Some(bg),
            _ => {}
        }
        self
    }

    /// Composite this node's ink over whatever is beneath it instead of painting an
    /// opaque cell background ([`BackgroundIntent::Inherit`]).
    ///
    /// On a text run the glyphs become `keep_bg` ink that rides the layer below (a
    /// stage/underlay shimmer, a sibling surface) with no opaque backing. On a box it
    /// means NO PAINT — the box lays no background cells at all, so the content beneath
    /// shows through unmodified (unlike `.background(..)`, and unlike filling with
    /// inherited-background spaces, which would erase the glyphs below). A silent no-op
    /// on kinds with no background to suppress. Works on both the raw [`Node`] path and
    /// the semantic compile path, and survives skin style overlays, because the intent
    /// is resolved at paint time, after styles are applied.
    pub fn over_backdrop(mut self) -> Self {
        self.background_intent = BackgroundIntent::Inherit;
        self
    }

    /// Set this node's [`BackgroundIntent`] explicitly. See [`Node::over_backdrop`].
    pub fn background_intent(mut self, intent: BackgroundIntent) -> Self {
        self.background_intent = intent;
        self
    }

    /// Mark every **text** node in this subtree to ink over the backdrop (seam #146
    /// "DEATH-TO-NORTON", render-path follow-on): each [`NodeKind::Text`],
    /// [`NodeKind::RichText`] and [`NodeKind::TextInput`] switches to
    /// [`BackgroundIntent::Inherit`], while boxes, borders, rasters, rules and every other
    /// kind keep [`BackgroundIntent::Paint`] untouched.
    ///
    /// This is the generic realization of the per-cell text background a skin bakes into its
    /// styles (`styles.*.bg(surface)`): those grammar-**interior** text cells are built deep
    /// inside a presenter and cannot be reached by an `Element::over_backdrop` on the outer
    /// element (lowering applies that intent to the outer node only). Applying this to a
    /// *compiled* grammar node reaches them, so a body painted into a standalone surface with
    /// [`crate::paint_over_backdrop`] and composited with a `raster()` rides the stage beneath
    /// it — the skin's opaque surface colour no longer fills behind the glyphs — while
    /// deliberate opaque chrome (a filled box, a rail, a status line built separately) stays
    /// exactly as before.
    ///
    /// Idempotent, and a no-op on a subtree with no text. Opt-in: a node never transformed by
    /// this renders byte-identically to today.
    pub fn over_backdrop_text(mut self) -> Self {
        self.ink_text_over_backdrop_in_place();
        self
    }

    fn ink_text_over_backdrop_in_place(&mut self) {
        if matches!(
            self.kind,
            NodeKind::Text { .. } | NodeKind::RichText { .. } | NodeKind::TextInput { .. }
        ) {
            self.background_intent = BackgroundIntent::Inherit;
        }
        for child in &mut self.children {
            child.ink_text_over_backdrop_in_place();
        }
    }

    pub fn add_child(&mut self, child: Node) {
        self.children.push(child);
    }

    pub fn child(mut self, child: Node) -> Self {
        self.children.push(child);
        self
    }

    pub fn children(mut self, children: Vec<Node>) -> Self {
        self.children = children;
        self
    }
}
