use crate::cell::{Cell, Color, Glyph, Style};
use unicode_segmentation::UnicodeSegmentation;

/// A 2D integer rectangle in cell coordinates.
///
/// Coverage uses half-open intervals with exclusive right/bottom endpoints
/// saturated at `u16::MAX`, matching the largest representable Surface extent.
/// Coordinate `u16::MAX` is therefore outside every rectangle. Constructors
/// preserve supplied dimensions; intersection and shrink normalize clipped
/// extents. No helper wraps coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Rect {
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0 || self.x == u16::MAX || self.y == u16::MAX
    }

    pub const fn contains(&self, x: u16, y: u16) -> bool {
        x >= self.x
            && x < self.x.saturating_add(self.width)
            && y >= self.y
            && y < self.y.saturating_add(self.height)
    }

    pub fn intersection(&self, other: &Rect) -> Rect {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = self
            .x
            .saturating_add(self.width)
            .min(other.x.saturating_add(other.width));
        let y2 = self
            .y
            .saturating_add(self.height)
            .min(other.y.saturating_add(other.height));

        if x2 > x1 && y2 > y1 {
            Rect::new(x1, y1, x2 - x1, y2 - y1)
        } else {
            Rect::new(0, 0, 0, 0)
        }
    }

    /// Shrinks the clipped rectangle inward on every side by `amount`.
    ///
    /// If either dimension is exhausted, returns an empty rectangle at the
    /// original origin. Oversized amounts never wrap; even zero shrink
    /// normalizes dimensions to the representable extent.
    pub fn shrink(&self, amount: u16) -> Rect {
        let width = self.width.min(u16::MAX - self.x);
        let height = self.height.min(u16::MAX - self.y);
        let twice = u32::from(amount) * 2;
        if u32::from(width) <= twice || u32::from(height) <= twice {
            return Rect::new(self.x, self.y, 0, 0);
        }
        Rect::new(
            self.x + amount,
            self.y + amount,
            width - twice as u16,
            height - twice as u16,
        )
    }
}

/// Border styling variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum BorderType {
    #[default]
    Single,
    Double,
    Rounded,
    Thick,
    Ascii,
}

impl BorderType {
    pub fn chars(
        &self,
    ) -> (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    ) {
        // (top_left, top_right, bottom_left, bottom_right, horizontal, vertical)
        match self {
            BorderType::Single => ("┌", "┐", "└", "┘", "─", "│"),
            BorderType::Double => ("╔", "╗", "╚", "╝", "═", "║"),
            BorderType::Rounded => ("╭", "╮", "╰", "╯", "─", "│"),
            BorderType::Thick => ("┏", "┓", "┗", "┛", "━", "┃"),
            BorderType::Ascii => ("+", "+", "+", "+", "-", "|"),
        }
    }
}

/// A clipped, translated mutable view over a sub-rectangle of a [`Surface`]
/// (issue #48 E-06). Drawing coordinates are **local** to the clip rect's
/// origin, and any write falling outside the clip region (or the surface) is
/// silently dropped — so dense painting into sub-regions (headers, strips,
/// panels-within-canvas) needs no per-call bounds guard. Writes delegate to the
/// surface's own `set_cell` / `print_str`, so wide-glyph and continuation
/// invariants are preserved. Obtain one with [`Surface::clip`].
pub struct SurfaceClip<'a> {
    surface: &'a mut Surface,
    clip: Rect,
}

impl SurfaceClip<'_> {
    /// The clip region's cell width (the local x-coordinate bound).
    pub fn width(&self) -> u16 {
        self.clip.width
    }
    /// The clip region's cell height (the local y-coordinate bound).
    pub fn height(&self) -> u16 {
        self.clip.height
    }

    /// Sets a cell at clip-local `(x, y)`. Returns `false` (a no-op) if the
    /// coordinate is outside the clip region or the underlying surface.
    pub fn set_cell(&mut self, x: u16, y: u16, cell: Cell) -> bool {
        if x >= self.clip.width || y >= self.clip.height {
            return false;
        }
        match (self.clip.x.checked_add(x), self.clip.y.checked_add(y)) {
            (Some(ax), Some(ay)) => self.surface.set_cell(ax, ay, cell),
            _ => false,
        }
    }

    /// Prints `text` at clip-local `(x, y)`, truncated to the clip region's
    /// right edge. Returns the number of columns advanced.
    pub fn print_str(&mut self, x: u16, y: u16, text: &str, style: Style) -> u16 {
        if x >= self.clip.width || y >= self.clip.height {
            return 0;
        }
        let (ax, ay) = match (self.clip.x.checked_add(x), self.clip.y.checked_add(y)) {
            (Some(ax), Some(ay)) => (ax, ay),
            _ => return 0,
        };
        let avail = self.clip.width - x;
        self.surface.print_str(ax, ay, text, style, Some(avail))
    }
}

/// A rectangular 2D framebuffer of cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<Cell>,
}

impl Surface {
    pub fn new(width: u16, height: u16) -> Self {
        let count = (width as usize) * (height as usize);
        Self {
            width,
            height,
            cells: vec![Cell::default(); count],
        }
    }

    /// Creates a fully transparent surface, used as a scratch layer for
    /// compositing overlays. Untouched cells contribute nothing.
    pub fn new_transparent(width: u16, height: u16) -> Self {
        let count = (width as usize) * (height as usize);
        Self {
            width,
            height,
            cells: vec![Cell::transparent(); count],
        }
    }

    /// Composites `src` onto this surface at the origin.
    ///
    /// Transparent source cells leave this surface untouched; style-only source
    /// cells merge their style onto the destination cell's style without
    /// replacing its glyph; opaque source cells replace the destination cell.
    pub fn blit_transparent_at(&mut self, src: &Surface, dx: u16, dy: u16) {
        self.blit_transparent_clipped(src, dx as i32, dy as i32, self.area());
    }

    /// Composites `src` onto this surface with a signed destination origin,
    /// writing only cells inside `clip`.
    ///
    /// This is the clipping-aware form used by the raster and camera nodes: a
    /// source may be partly (or fully) off the clip rectangle, including negative
    /// origins. **Clipping wins over glyph shape:** a width-2 glyph is placed
    /// only when *both* its lead and its continuation cell lie inside the
    /// effective clip rectangle. If either would fall outside, the glyph is
    /// suppressed entirely, so a wide glyph can never leak a continuation cell
    /// beyond a viewport/layer boundary. Continuation cells are never blitted
    /// directly; the lead's [`Surface::set_cell`] creates them.
    /// Resolve a `keep_bg` ("over backdrop" / seam #146) cell against the destination
    /// already at `(x, y)`. The `transparent` flag — not merely a `None` background — is
    /// the discriminator (DEATH-TO-NORTON L1):
    ///
    /// * A TRANSPARENT destination (a `Stack`'s fresh scratch layer, where siblings
    ///   composite separately) carries no background YET. Keep bg `None` and leave the
    ///   flag set, so the inheritance rides down to the first real layer beneath.
    /// * An OPAQUE destination is the resolution BOUNDARY. A real background is inherited.
    ///   A `None` background on an opaque cell is an explicit terminal-default occluder
    ///   (the root surface floor, or a region cleared to the terminal default): resolve to
    ///   [`Color::Reset`] rather than riding past it into a deeper layer whose colour it
    ///   must not borrow. Either way the flag is consumed, so no unresolved inherit can
    ///   escape to the renderer.
    ///
    /// The same rule governs the blit path (`Stack` compositing) and direct text painting
    /// ([`Surface::print_str_over_backdrop`]).
    fn resolve_keep_bg_over_dst(&self, x: u16, y: u16, mut cell: Cell, defer_floor: bool) -> Cell {
        let dst = self.get(x, y);
        // "Not yet settled": a transparent scratch cell, OR a destination that is itself an
        // unresolved `keep_bg` inherit (its own flag still set, no real background chosen).
        // In both cases no background has been committed under this cell, so the inheritance
        // must ride PAST it rather than borrow a colour that was never there. Treating a lower
        // unresolved inherit as an opaque boundary would settle this glyph to `Color::Reset`
        // the moment two inherited glyphs stacked in one scratch cell (DEATH-TO-NORTON L1,
        // defect B): nested compositing would diverge from the flat path. An opaque,
        // already-resolved cell (`keep_bg` clear) stays the resolution boundary — including
        // the terminal-default floor, whose `None` background still resolves to `Color::Reset`.
        let unsettled = dst.map(|d| d.transparent || d.keep_bg).unwrap_or(true);
        // `defer_floor` is the over-backdrop STANDALONE PAINT mode (seam #146 render-path
        // follow-on, leg a / [`Surface::print_str_over_backdrop`] via [`crate::paint_over_backdrop`]).
        // A standalone surface (`Surface::new`) is an OPAQUE `Cell::default` floor that carries
        // no real background of its own (`bg == None`); it is destined to be composited over a
        // real stage by a later `raster()` blit. In that mode such a bare floor is NOT a
        // resolution boundary: the inherit must ride the blit rather than settle to
        // `Color::Reset` against a colour that was never there — which is what consumes the
        // flag today and lands the glyph opaque over the stage. A real opaque background
        // (`bg == Some`) still resolves now, so nested compositing *within* the standalone
        // surface (e.g. text over a filled panel) is unchanged. Off by default, so the blit
        // path and ordinary paint stay byte-identical.
        let bare_floor = dst
            .map(|d| !d.transparent && !d.keep_bg && d.style.bg.is_none())
            .unwrap_or(false);
        if unsettled || (defer_floor && bare_floor) {
            cell.style.bg = None;
            cell.keep_bg = true;
        } else {
            cell.style.bg = Some(dst.and_then(|d| d.style.bg).unwrap_or(Color::Reset));
            cell.keep_bg = false;
        }
        cell
    }

    pub fn blit_transparent_clipped(&mut self, src: &Surface, dx: i32, dy: i32, clip: Rect) {
        let clip = self.area().intersection(&clip);
        if clip.is_empty() {
            return;
        }
        for y in 0..src.height {
            for x in 0..src.width {
                let Some(c) = src.get(x, y) else { continue };
                if c.transparent {
                    continue;
                }
                // Continuations are owned by their lead; blitting them directly
                // could create a dangling half-glyph at a clip boundary.
                if c.is_continuation {
                    continue;
                }
                let tx = dx + x as i32;
                let ty = dy + y as i32;
                if tx < clip.x as i32 || ty < clip.y as i32 {
                    continue;
                }
                let (tx, ty) = (tx as u16, ty as u16);
                if !clip.contains(tx, ty) {
                    continue;
                }
                if c.style_only {
                    if let Some(dst) = self.get_mut(tx, ty) {
                        dst.style = dst.style.overlay(c.style);
                    }
                    continue;
                }
                // A keep-dest-bg cell (seam #146 show-through) writes its glyph and
                // foreground but inherits the destination cell's background, so a kitty
                // placeholder body composites its straight alpha over whatever was already
                // painted here (the shimmer underlay) rather than a flat fill. Every other
                // cell is placed exactly as before.
                //
                // The flag is CONSUMED only once a real background is found under the cell.
                // A `Stack` composites each child through its own fresh transparent scratch
                // layer (see `paint_node`), so the first destination a show-through cell meets
                // is usually that transparent layer, whose bg is `None` — the underlay lives on
                // a sibling layer composited separately. If we cleared the flag there we would
                // bake `None` (terminal-default black) and overwrite the underlay on the next
                // composite. Instead, while the destination has no background we keep bg `None`
                // AND leave the flag set, so the inheritance rides down through every
                // transparent scratch layer and resolves against the first layer that actually
                // carries a background — the composited underlay.
                let cell = if c.keep_bg {
                    // The blit is the compositing step (a `raster()`/`Stack` layer landing on
                    // the real stage): resolve against whatever is actually beneath, never
                    // defer. The standalone-paint floor deferral is a property of the paint
                    // writers only (`defer_floor`), not of compositing.
                    self.resolve_keep_bg_over_dst(tx, ty, c.clone(), false)
                } else {
                    c.clone()
                };
                if cell.glyph.display_width == 2 {
                    // Both halves must fit inside the clip; otherwise suppress.
                    let cont_x = tx.saturating_add(1);
                    let fits = tx.checked_add(1).is_some()
                        && clip.contains(cont_x, ty)
                        && self.contains_for_wide(cont_x, ty);
                    if fits {
                        self.set_cell(tx, ty, cell);
                    }
                    continue;
                }
                self.set_cell(tx, ty, cell);
            }
        }
    }

    /// True when `(x, y)` is inside the surface and can host a wide continuation.
    #[inline]
    fn contains_for_wide(&self, x: u16, y: u16) -> bool {
        x < self.width && y < self.height
    }

    /// Composites `src` onto this surface at the origin.
    pub fn blit_transparent(&mut self, src: &Surface) {
        self.blit_transparent_at(src, 0, 0);
    }

    /// Applies a dim veil to `rect`.
    ///
    /// Transparent cells in the region become style-only dim cells (so they can
    /// later be composited as a veil); opaque cells get the dim attribute merged
    /// in place.
    pub fn apply_dim_rect(&mut self, rect: Rect) {
        let inter = self.area().intersection(&rect);
        if inter.is_empty() {
            return;
        }
        for y in inter.y..(inter.y + inter.height) {
            for x in inter.x..(inter.x + inter.width) {
                if let Some(idx) = self.index(x, y) {
                    if self.cells[idx].transparent {
                        self.cells[idx] = Cell::style_overlay(Style::new().dim());
                    } else {
                        self.cells[idx].style = self.cells[idx].style.overlay(Style::new().dim());
                    }
                }
            }
        }
    }

    pub fn area(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    #[inline]
    pub fn index(&self, x: u16, y: u16) -> Option<usize> {
        if x < self.width && y < self.height {
            Some((y as usize) * (self.width as usize) + (x as usize))
        } else {
            None
        }
    }

    #[inline]
    pub fn get(&self, x: u16, y: u16) -> Option<&Cell> {
        self.index(x, y).map(|i| &self.cells[i])
    }

    /// Flattens the surface into visible text lines — one `String` per row, with
    /// wide-glyph continuation cells collapsed into their lead grapheme, empty
    /// cells rendered as spaces, and trailing blanks trimmed. Styles and wire
    /// encoding are dropped: this is "what the screen says", for headless
    /// snapshot assertions (issue #48 E-02).
    pub fn to_visible_lines(&self) -> Vec<String> {
        (0..self.height)
            .map(|y| {
                let mut line = String::new();
                for x in 0..self.width {
                    if let Some(cell) = self.get(x, y) {
                        if cell.is_continuation {
                            continue;
                        }
                        if cell.glyph.is_empty() {
                            line.push(' ');
                        } else {
                            line.push_str(cell.glyph.grapheme.as_str());
                        }
                    }
                }
                line.trim_end().to_string()
            })
            .collect()
    }

    #[inline]
    pub fn get_mut(&mut self, x: u16, y: u16) -> Option<&mut Cell> {
        if let Some(i) = self.index(x, y) {
            Some(&mut self.cells[i])
        } else {
            None
        }
    }

    /// Sets a cell with wide glyph overwrite protection.
    ///
    /// Invariants:
    /// - Overwriting a continuation cell clears its preceding wide lead glyph.
    /// - Overwriting a wide lead cell clears its trailing continuation cell.
    /// - Placing a wide glyph clears any overlapping wide glyph continuation.
    /// - Wide glyphs at the rightmost boundary are not split; space is emitted instead.
    pub fn set_cell(&mut self, x: u16, y: u16, cell: Cell) -> bool {
        let idx = match self.index(x, y) {
            Some(i) => i,
            None => return false,
        };

        // If current cell is a continuation, clear the lead cell to its left
        if self.cells[idx].is_continuation && x > 0 {
            let left_idx = idx - 1;
            let left_style = self.cells[left_idx].style;
            self.cells[left_idx] = Cell::space(left_style);
        }

        // If current cell is a wide lead, clear the continuation cell to its right
        if self.cells[idx].glyph.display_width == 2 && x + 1 < self.width {
            let right_idx = idx + 1;
            let right_style = self.cells[right_idx].style;
            self.cells[right_idx] = Cell::space(right_style);
        }

        if cell.glyph.display_width == 2 {
            // Cannot place wide character at the right edge
            if x + 1 >= self.width {
                self.cells[idx] = Cell::space(cell.style);
                return false;
            }

            let next_idx = idx + 1;
            // If the next cell was itself a wide lead, clear its continuation cell
            if self.cells[next_idx].glyph.display_width == 2 && x + 2 < self.width {
                let right2_idx = idx + 2;
                let right2_style = self.cells[right2_idx].style;
                self.cells[right2_idx] = Cell::space(right2_style);
            }

            let style = cell.style;
            self.cells[idx] = cell;
            self.cells[next_idx] = Cell::continuation(style);
        } else {
            self.cells[idx] = cell;
        }

        true
    }

    /// Returns a [`SurfaceClip`] view restricted to `rect` (issue #48 E-06):
    /// a clipped, translated `&mut` handle whose `set_cell` / `print_str` use
    /// coordinates local to `rect` and drop anything outside it.
    pub fn clip(&mut self, rect: Rect) -> SurfaceClip<'_> {
        SurfaceClip {
            surface: self,
            clip: rect,
        }
    }

    /// Prints a string at (x, y) respecting grapheme clusters, styles, and wide character boundaries.
    /// Returns the number of columns advanced.
    pub fn print_str(
        &mut self,
        x: u16,
        y: u16,
        text: &str,
        style: Style,
        max_width: Option<u16>,
    ) -> u16 {
        self.print_str_clipped(x, y, text, style, max_width, false, false)
            .0
    }

    /// Like [`print_str`](Self::print_str), but each printed glyph composites its
    /// foreground over whatever background is already beneath it instead of carrying
    /// an opaque cell background (the `keep_bg` / "over backdrop" intent, seam #146).
    /// Used for ink that rides a stage/underlay — the text's own `style.bg` is dropped
    /// and the compositor resolves the background at blit time. Returns columns advanced.
    ///
    /// `defer_floor` is the standalone-paint deferral (seam #146 render-path follow-on):
    /// when true, an inherit painted onto a bare opaque floor (`Surface::new`, `bg == None`)
    /// keeps its flag to resolve against a later `raster()` composite instead of settling to
    /// `Color::Reset` here. See [`Surface::resolve_keep_bg_over_dst`].
    pub(crate) fn print_str_over_backdrop(
        &mut self,
        x: u16,
        y: u16,
        text: &str,
        style: Style,
        max_width: Option<u16>,
        defer_floor: bool,
    ) -> u16 {
        self.print_str_clipped(x, y, text, style, max_width, true, defer_floor)
            .0
    }

    /// Places `cell` at `(x, y)` so its background rides whatever is already beneath it (the
    /// `keep_bg` / "over backdrop" intent, seam #146) instead of its own opaque style
    /// background. The per-cell twin of [`print_str_over_backdrop`](Self::print_str_over_backdrop),
    /// for painters that build their own glyph cells (the text input). The resolution rule is
    /// identical: a transparent — or itself still-unresolved — destination keeps the flag for a
    /// later composite; an opaque, settled one resolves now. `defer_floor` additionally keeps
    /// the flag over a bare opaque floor for the standalone-paint mode (see
    /// [`Surface::print_str_over_backdrop`]). Returns whether the cell was placed.
    pub(crate) fn set_cell_over_backdrop(
        &mut self,
        x: u16,
        y: u16,
        cell: Cell,
        defer_floor: bool,
    ) -> bool {
        let resolved = self.resolve_keep_bg_over_dst(x, y, cell, defer_floor);
        self.set_cell(x, y, resolved)
    }

    /// [`print_str`](Self::print_str), also reporting whether the text was cut short (a line
    /// break, or a glyph that did not fit) rather than printed to its end. A caller laying
    /// several spans on one row must stop at a cut span: continuing would paint a later span
    /// into the columns the cut text gave up.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn print_str_clipped(
        &mut self,
        x: u16,
        y: u16,
        text: &str,
        style: Style,
        max_width: Option<u16>,
        keep_bg: bool,
        defer_floor: bool,
    ) -> (u16, bool) {
        if y >= self.height || x >= self.width {
            return (0, !text.is_empty());
        }

        let max_adv = max_width.unwrap_or(self.width.saturating_sub(x));
        let end_x = (x + max_adv).min(self.width);

        let mut curr_x = x;
        let mut cut = false;
        for grapheme in text.graphemes(true) {
            if grapheme == "\r" || grapheme == "\n" {
                cut = true;
                break;
            }
            // Never allow terminal control characters to reach the cell model:
            // untrusted text must not be able to inject ESC/OSC/CSI sequences.
            if grapheme.chars().any(|c| c.is_control()) {
                continue;
            }

            let glyph = Glyph::new(grapheme);
            let w = glyph.display_width as u16;

            if w == 0 {
                // Zero-width character: append to previous glyph if possible
                if curr_x > x {
                    let prev_idx = if curr_x > 1
                        && self.cells[self.index(curr_x - 1, y).unwrap()].is_continuation
                    {
                        self.index(curr_x - 2, y).unwrap()
                    } else {
                        self.index(curr_x - 1, y).unwrap()
                    };
                    self.cells[prev_idx].glyph.grapheme.push_str(grapheme);
                }
                continue;
            }

            if curr_x + w > end_x {
                cut = true;
                break;
            }

            let base = Cell::new(glyph, style);
            let cell = if keep_bg {
                // Ink over a backdrop: resolve the inherited background against whatever
                // this surface already holds here. An opaque parent fill resolves now; a
                // transparent layer keeps the flag to resolve on a later composite — the
                // same rule as the blit path. In standalone-paint mode (`defer_floor`) a bare
                // opaque floor also keeps the flag, so a grammar painted into `Surface::new`
                // rides the stage of a later `raster()` rather than settling here.
                self.resolve_keep_bg_over_dst(curr_x, y, base, defer_floor)
            } else {
                base
            };
            self.set_cell(curr_x, y, cell);
            curr_x += w;
        }

        (curr_x - x, cut)
    }

    /// Fills a rectangular region with a given cell.
    pub fn fill_rect(&mut self, rect: Rect, cell: Cell) {
        let inter = self.area().intersection(&rect);
        if inter.is_empty() {
            return;
        }

        for y in inter.y..(inter.y + inter.height) {
            for x in inter.x..(inter.x + inter.width) {
                self.set_cell(x, y, cell.clone());
            }
        }
    }

    /// Draws a border within the given rectangle.
    pub fn draw_border(&mut self, rect: Rect, border_type: BorderType, style: Style) {
        if rect.width < 2 || rect.height < 2 {
            return;
        }

        let (tl, tr, bl, br, h, v) = border_type.chars();

        // Corners
        self.set_cell(rect.x, rect.y, Cell::new(Glyph::new(tl), style));
        self.set_cell(
            rect.x + rect.width - 1,
            rect.y,
            Cell::new(Glyph::new(tr), style),
        );
        self.set_cell(
            rect.x,
            rect.y + rect.height - 1,
            Cell::new(Glyph::new(bl), style),
        );
        self.set_cell(
            rect.x + rect.width - 1,
            rect.y + rect.height - 1,
            Cell::new(Glyph::new(br), style),
        );

        // Top and bottom edges
        for x in (rect.x + 1)..(rect.x + rect.width - 1) {
            self.set_cell(x, rect.y, Cell::new(Glyph::new(h), style));
            self.set_cell(x, rect.y + rect.height - 1, Cell::new(Glyph::new(h), style));
        }

        // Left and right edges
        for y in (rect.y + 1)..(rect.y + rect.height - 1) {
            self.set_cell(rect.x, y, Cell::new(Glyph::new(v), style));
            self.set_cell(rect.x + rect.width - 1, y, Cell::new(Glyph::new(v), style));
        }
    }

    /// Resizes the surface, preserving existing cell contents.
    pub fn resize(&mut self, new_width: u16, new_height: u16) {
        if self.width == new_width && self.height == new_height {
            return;
        }

        let mut new_cells = vec![Cell::default(); (new_width as usize) * (new_height as usize)];
        let copy_w = self.width.min(new_width) as usize;
        let copy_h = self.height.min(new_height) as usize;

        for y in 0..copy_h {
            let old_start = y * (self.width as usize);
            let new_start = y * (new_width as usize);
            new_cells[new_start..(new_start + copy_w)]
                .clone_from_slice(&self.cells[old_start..(old_start + copy_w)]);
        }

        self.width = new_width;
        self.height = new_height;
        self.cells = new_cells;
    }

    pub fn clear(&mut self) {
        for cell in &mut self.cells {
            cell.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_print_ascii() {
        let mut surface = Surface::new(10, 2);
        let adv = surface.print_str(1, 0, "hello", Style::default(), None);
        assert_eq!(adv, 5);
        assert_eq!(surface.get(1, 0).unwrap().glyph.grapheme.as_str(), "h");
        assert_eq!(surface.get(5, 0).unwrap().glyph.grapheme.as_str(), "o");
        assert_eq!(surface.get(6, 0).unwrap().glyph.grapheme.as_str(), " ");
    }

    #[test]
    fn keep_bg_resolves_over_a_background_and_propagates_through_a_transparent_layer() {
        // Seam #146 show-through: a keep_bg placeholder cell inherits the destination's
        // background, but ONLY once it meets a real one. Over a transparent scratch layer
        // (what a Stack hands each child) it must keep bg `None` and leave the flag set, so
        // the inheritance survives to the next composite instead of baking black.
        use crate::cell::Color;
        let shimmer = Color::Rgb(20, 11, 30);

        let mut src = Surface::new_transparent(1, 1);
        let mut ph = Cell::new(Glyph::new("X"), Style::new().fg(Color::Rgb(1, 2, 3)));
        ph.keep_bg = true;
        src.set_cell(0, 0, ph);

        // (a) Over a destination that carries a background: inherit it, consume the flag.
        let mut colored = Surface::new(1, 1);
        colored.set_cell(0, 0, Cell::space(Style::new().bg(shimmer)));
        colored.blit_transparent_clipped(&src, 0, 0, colored.area());
        let got = colored.get(0, 0).unwrap();
        assert_eq!(got.glyph.grapheme.as_str(), "X");
        assert_eq!(got.style.fg, Some(Color::Rgb(1, 2, 3)));
        assert_eq!(got.style.bg, Some(shimmer), "keep_bg inherits the real bg");
        assert!(!got.keep_bg, "flag consumed once a real bg was found");

        // (b) Over a transparent scratch layer: no bg yet, so keep `None` and KEEP the flag.
        let mut scratch = Surface::new_transparent(1, 1);
        scratch.blit_transparent_clipped(&src, 0, 0, scratch.area());
        let mid = scratch.get(0, 0).unwrap();
        assert_eq!(mid.glyph.grapheme.as_str(), "X");
        assert_eq!(
            mid.style.bg, None,
            "nothing to inherit on a transparent layer"
        );
        assert!(mid.keep_bg, "flag must survive a transparent scratch layer");

        // (c) Composite that scratch onto the real underlay: now it resolves.
        let mut under = Surface::new(1, 1);
        under.set_cell(0, 0, Cell::space(Style::new().bg(shimmer)));
        under.blit_transparent_clipped(&scratch, 0, 0, under.area());
        let out = under.get(0, 0).unwrap();
        assert_eq!(
            out.style.bg,
            Some(shimmer),
            "inheritance lands on the underlay"
        );
        assert!(!out.keep_bg);
    }

    #[test]
    fn test_wide_cjk_placement() {
        let mut surface = Surface::new(10, 2);
        let adv = surface.print_str(0, 0, "你好", Style::default(), None);
        assert_eq!(adv, 4);

        // First character
        let c0 = surface.get(0, 0).unwrap();
        assert_eq!(c0.glyph.grapheme.as_str(), "你");
        assert_eq!(c0.glyph.display_width, 2);
        assert!(!c0.is_continuation);

        let c1 = surface.get(1, 0).unwrap();
        assert!(c1.is_continuation);

        // Second character
        let c2 = surface.get(2, 0).unwrap();
        assert_eq!(c2.glyph.grapheme.as_str(), "好");
        assert_eq!(c2.glyph.display_width, 2);
        assert!(!c2.is_continuation);

        let c3 = surface.get(3, 0).unwrap();
        assert!(c3.is_continuation);
    }

    #[test]
    fn test_wide_overwrite_continuation() {
        // If we write at the continuation cell of a wide character, the lead character MUST be cleared
        let mut surface = Surface::new(10, 2);
        surface.print_str(0, 0, "你", Style::default(), None);
        assert_eq!(surface.get(0, 0).unwrap().glyph.grapheme.as_str(), "你");
        assert!(surface.get(1, 0).unwrap().is_continuation);

        // Overwrite column 1 with 'x'
        surface.set_cell(1, 0, Cell::new(Glyph::new("x"), Style::default()));

        // Column 0 must now be space, NOT half of "你"
        assert_eq!(surface.get(0, 0).unwrap().glyph.grapheme.as_str(), " ");
        assert_eq!(surface.get(1, 0).unwrap().glyph.grapheme.as_str(), "x");
        assert!(!surface.get(1, 0).unwrap().is_continuation);
    }

    #[test]
    fn test_wide_overwrite_lead_with_single() {
        // If we overwrite a wide lead with a single-width character, the continuation MUST be cleared
        let mut surface = Surface::new(10, 2);
        surface.print_str(0, 0, "你", Style::default(), None);
        assert!(surface.get(1, 0).unwrap().is_continuation);

        // Overwrite column 0 with 'a'
        surface.set_cell(0, 0, Cell::new(Glyph::new("a"), Style::default()));

        assert_eq!(surface.get(0, 0).unwrap().glyph.grapheme.as_str(), "a");
        // Column 1 must now be space, not continuation
        assert!(!surface.get(1, 0).unwrap().is_continuation);
        assert_eq!(surface.get(1, 0).unwrap().glyph.grapheme.as_str(), " ");
    }

    #[test]
    fn test_wide_boundary_clipping() {
        // A wide character at the right edge must not overflow
        let mut surface = Surface::new(3, 1);
        // Col 2 cannot hold a 2-width character (would need col 2 and 3)
        let adv = surface.print_str(2, 0, "你", Style::default(), None);
        assert_eq!(adv, 0);
        // Cell 2 should remain space
        assert_eq!(surface.get(2, 0).unwrap().glyph.grapheme.as_str(), " ");
    }

    // -----------------------------------------------------------------------
    // Wide-glyph clip containment (clipping wins over glyph shape).
    // -----------------------------------------------------------------------

    fn wide_at(x: u16) -> Surface {
        let mut s = Surface::new_transparent(8, 1);
        s.print_str(x, 0, "你", Style::default(), None);
        s
    }

    #[test]
    fn wide_glyph_fully_inside_clip_is_placed() {
        let mut dst = Surface::new(8, 1);
        dst.blit_transparent_clipped(&wide_at(2), 0, 0, Rect::new(0, 0, 8, 1));
        assert_eq!(dst.get(2, 0).unwrap().glyph.grapheme.as_str(), "你");
        assert!(dst.get(3, 0).unwrap().is_continuation);
    }

    #[test]
    fn wide_glyph_lead_on_final_clip_column_does_not_leak_continuation() {
        let mut dst = Surface::new(8, 1);
        dst.print_str(0, 0, "abcdefgh", Style::default(), None);
        // Clip is columns 0..=3, so column 3 is the final visible column. A wide
        // glyph whose lead lands on column 3 cannot be placed.
        dst.blit_transparent_clipped(&wide_at(3), 0, 0, Rect::new(0, 0, 4, 1));
        // Nothing leaked to column 4 (outside the clip) ...
        assert_eq!(dst.get(4, 0).unwrap().glyph.grapheme.as_str(), "e");
        assert!(!dst.get(4, 0).unwrap().is_continuation);
        // ... and the base inside the clip is untouched (glyph suppressed).
        assert_eq!(dst.get(3, 0).unwrap().glyph.grapheme.as_str(), "d");
        assert!(!dst.get(3, 0).unwrap().is_continuation);
    }

    #[test]
    fn wide_glyph_left_clipped_does_not_leave_half_glyph() {
        let mut dst = Surface::new(8, 1);
        dst.print_str(0, 0, "abcdefgh", Style::default(), None);
        // The lead (column 1) is outside the clip (clip starts at 2); only the
        // continuation would have been inside. It must not be written.
        dst.blit_transparent_clipped(&wide_at(1), 0, 0, Rect::new(2, 0, 4, 1));
        assert!(!dst.get(2, 0).unwrap().is_continuation);
        assert_eq!(dst.get(2, 0).unwrap().glyph.grapheme.as_str(), "c");
        assert_eq!(dst.get(1, 0).unwrap().glyph.grapheme.as_str(), "b");
    }

    #[test]
    fn wide_glyph_cannot_escape_the_surface_right_edge() {
        let mut dst = Surface::new(4, 1);
        dst.print_str(0, 0, "abcd", Style::default(), None);
        // Lead at the surface's final column: no room for a continuation.
        dst.blit_transparent_clipped(&wide_at(3), 0, 0, Rect::new(0, 0, 4, 1));
        assert_eq!(dst.get(3, 0).unwrap().glyph.grapheme.as_str(), "d");
        assert!(!dst.get(3, 0).unwrap().is_continuation);
    }

    #[test]
    fn test_border_drawing() {
        let mut surface = Surface::new(5, 3);
        surface.draw_border(Rect::new(0, 0, 5, 3), BorderType::Rounded, Style::default());
        assert_eq!(surface.get(0, 0).unwrap().glyph.grapheme.as_str(), "╭");
        assert_eq!(surface.get(4, 0).unwrap().glyph.grapheme.as_str(), "╮");
        assert_eq!(surface.get(0, 2).unwrap().glyph.grapheme.as_str(), "╰");
        assert_eq!(surface.get(4, 2).unwrap().glyph.grapheme.as_str(), "╯");
        assert_eq!(surface.get(1, 0).unwrap().glyph.grapheme.as_str(), "─");
        assert_eq!(surface.get(0, 1).unwrap().glyph.grapheme.as_str(), "│");
    }
}
