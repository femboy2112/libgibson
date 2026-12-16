use crate::ansi::AnsiCompiler;
use crate::cell::{RichText, Style};
use crate::diff::compute_diff;
use crate::layout::compute_layout;
use crate::node::{Node, WrapMode};
use crate::painter::paint;
use crate::session::TerminalSession;
use crate::surface::Surface;
use crate::transaction::TerminalTransaction;
use std::io::{self, Write};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

/// Operating mode of the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum RenderMode {
    /// Default inline mode: coexists with normal terminal scrollback history.
    #[default]
    Inline,
    /// Fullscreen mode: owns the terminal using the alternate screen buffer.
    Fullscreen,
}

/// Which mechanism was used to insert history above the live region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InsertStrategy {
    /// Print the history rows and use `CSI L` (Insert Lines) at the region top,
    /// so the existing live framebuffer is not repainted at all.
    InsertLineFastPath,
    /// Erase from the region top down, print the history rows, then repaint the
    /// preserved live framebuffer and restore the exact cursor state.
    RepaintFallback,
}

impl InsertStrategy {
    pub fn used_fallback(self) -> bool {
        matches!(self, InsertStrategy::RepaintFallback)
    }
}

/// Explicit physical live-region anchor.
///
/// The renderer owns more physical state than the cell framebuffer: the hardware
/// cursor position/visibility and the live-region anchor. A terminal resize
/// (which may reflow) invalidates the relationship between the previous surface,
/// the live-region height and the physical rows, so the anchor becomes
/// [`AnchorState::Invalid`] and must be re-established before ordinary diff
/// rendering resumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnchorState {
    /// No trustworthy anchor; the next frame must fully re-establish the region.
    Invalid,
    /// The live region was rendered coherently at this terminal geometry.
    Stable {
        cols: u16,
        rows: u16,
        live_height: u16,
    },
}

/// How an inline live region is re-established after a terminal resize (issue #403).
///
/// Set with [`Context::set_inline_resize_policy`](crate::Context::set_inline_resize_policy) or
/// [`Renderer::set_inline_resize_policy`]. Fullscreen rendering owns its canvas and is unaffected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum InlineResizePolicy {
    /// The default, and the v0.7.2 behavior byte for byte: the first frame after a resize erases
    /// only from the cursor row down. It never moves above the cursor, so it cannot touch
    /// committed history on any terminal. The cost is cosmetic: rows of the old live region
    /// above the cursor stay on screen above the new region, or get scrolled into scrollback.
    #[default]
    PreserveAbove,
    /// Reclaim the old live region's rows: the first frame after a resize rewinds to the old
    /// region's top, then erases to the end of the screen. `clear_live_region`, commits and
    /// history insertions issued before that frame use the same bounded erase. The live viewport
    /// is clean.
    ///
    /// **Premise:** the terminal keeps the cursor on its own line when it shrinks (dropping blank
    /// rows below the cursor, then pushing rows off the top into scrollback). Verified on tmux
    /// and on the `vt100` crate's model since 0.18, which follows xterm. Unverified on kitty and
    /// VTE. A terminal that instead clamps the cursor upward without scrolling (the `vt100` 0.16
    /// model) breaks the premise. There, the rewind can reach and erase committed history. See
    /// [`ReanchorReport`] for the full contract and its limitation.
    ReclaimLiveRows,
}

/// What the renderer did to re-establish its live region after a terminal geometry change
/// (issue #403). Reported on [`FrameReport::reanchor`] for the frame that re-anchored.
///
/// # The inline resize contract under [`InlineResizePolicy::ReclaimLiveRows`]
///
/// A terminal applies a resize *before* the application hears about it. Mainstream emulators
/// (xterm, VTE, kitty, tmux, and the `vt100` crate since 0.18) keep the cursor on its own line:
/// a shrink drops blank rows below the cursor and then pushes rows off the top into scrollback,
/// and a grow may pull scrollback rows back down. Live-region rows are painted with autowrap
/// off, so they never carry a soft-wrap flag and a reflowing terminal cannot merge them. The
/// rows of the old live region that are still on screen therefore sit directly above the
/// cursor, exactly [`rewound_rows`](Self::rewound_rows) rows up, and nothing committed lies in
/// between.
///
/// On the first inline frame after a resize the renderer rewinds that many rows (the terminal
/// clamps the move at the top of the screen) and erases to the end of the screen before
/// allocating the new region. The live viewport is then clean and committed history above the
/// region is never touched. [`Context::clear_live_region`](crate::Context::clear_live_region),
/// commits and history insertions issued after a resize but before the next frame follow the same
/// bounded erase.
///
/// **Limitation.** Rows the *terminal* pushed into scrollback during a shrink are out of reach
/// of any escape sequence. They stay in scrollback as the last image of that frame, and a later
/// grow that pulls scrollback back down can show them again above the live region. Use
/// [`RenderMode::Fullscreen`] (which owns the canvas) or re-commit a transcript when pristine
/// scrollback matters. An emulator that clamps the cursor upward on a shrink *without* scrolling
/// would break the rows-above-the-cursor premise; none of the emulators above does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReanchorReport {
    /// Terminal geometry `(cols, rows)` of the last frame before the resize.
    pub from: (u16, u16),
    /// Terminal geometry `(cols, rows)` of the re-anchored frame.
    pub to: (u16, u16),
    /// Height of the live region before the resize.
    pub previous_live_height: u16,
    /// Rows the renderer moved up before erasing: the cursor's row inside the old region. Zero
    /// under [`InlineResizePolicy::PreserveAbove`], in fullscreen mode, when the cursor was on
    /// the region's top row, or when the frame recovered from an uncertain (torn) write instead.
    pub rewound_rows: u16,
}

/// Rust-side timing/accounting snapshot for the most recent live frame.
///
/// This deliberately does not extend the ABI-v1 RenderStats layout. Generation
/// covers layout, paint, diff and ANSI transaction construction; write covers the
/// blocking writer write/flush. It measures only stages LibGibson owns and does
/// not claim anything about compositor/display presentation time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct FrameReport {
    pub exact_changed_cells: usize,
    pub affected_cells: usize,
    pub total_cells: usize,
    pub bytes_emitted: usize,
    pub full_repaint: bool,
    pub generation_duration: Duration,
    pub write_duration: Duration,
    /// `Some` for the frame that re-established the live region after a terminal geometry
    /// change (issue #403); `None` otherwise.
    pub reanchor: Option<ReanchorReport>,
}

impl FrameReport {
    pub fn total_duration(&self) -> Duration {
        self.generation_duration + self.write_duration
    }
}

/// The core differential terminal renderer.
pub struct Renderer {
    pub mode: RenderMode,
    previous_surface: Option<Surface>,
    compiler: AnsiCompiler,
    pub live_region_height: u16,
    pub last_cursor_y: u16,
    pub last_cursor_x: u16,
    /// Physical cursor visibility as last committed.
    pub last_cursor_visible: Option<bool>,
    /// The cursor requested by the last painted frame (region-relative).
    last_cursor_desired: Option<(u16, u16)>,
    fullscreen_hidden_cursor_home: bool,
    pub anchor: AnchorState,
    last_terminal_size: Option<(u16, u16)>,

    // --- accounting (absolute counters, mirrored into Context stats) ---
    pub total_frame_bytes: u64,
    pub total_commit_bytes: u64,
    pub total_insertion_bytes: u64,
    pub total_control_bytes: u64,
    pub anchor_resyncs: u64,
    pub history_insertions: u64,
    pub fast_insertions: u64,
    pub fallback_insertions: u64,
    pub last_insert_strategy: Option<InsertStrategy>,

    /// When true, the renderer records the explicit coordinates of this frame's
    /// dirty cells (for damage-map debug overlays). Off by default: it allocates.
    pub capture_damage: bool,
    last_dirty_cells: Vec<(u16, u16)>,
    /// Exact semantic changed-cell count of the most recent rendered frame
    /// (issue #47) — the precomputed `SurfaceDiff::exact_changed_cell_count()`,
    /// distinct from the logical `last_dirty_cells` footprint. Always updated
    /// (a single scalar, so no `capture_damage` gate).
    last_exact_changed: usize,
    last_frame_report: FrameReport,
    /// The color depth the most recent frame was emitted at. A mid-session change
    /// away from this (via `Context::set_color_depth`) forces an in-place restyle
    /// repaint on the next frame, so a depth change after the first render is no
    /// longer left stale on screen (closes the J1a/J1b "set depth before the first
    /// render" caveat).
    last_emitted_depth: Option<crate::capability::ColorDepth>,
    /// A commit FAILED, possibly after a partial write (RXIV Gate G3): the terminal may hold a torn
    /// prefix of a frame, so the renderer's belief about the physical screen (the previous surface,
    /// the SGR the compiler thinks is set, the cursor, the inline region) is void. The next frame
    /// re-establishes everything instead of diffing against a belief that is no longer true.
    physical_uncertain: bool,
    /// A frame that had to RE-ANCHOR (the terminal geometry changed) failed without delivering a
    /// byte: the geometry was already observed, so the retry must still owe the canvas reset the
    /// resize required (RXIV review finding 3). Cleared when a frame lands.
    owed_reanchor: bool,
    /// The re-anchor a geometry change made due (issue #403): what to rewind before erasing, and
    /// what to report. Survives a frame that failed without delivering a byte; consumed by the
    /// frame that lands.
    pending_reanchor: Option<ReanchorReport>,
    inline_resize_policy: InlineResizePolicy,
    inline_resize_bottom_reservation: bool,
    inline_full_height_anchor: bool,
    /// The last successful transaction placed the maximal live region below row zero.
    inline_top_reserved: bool,
    /// The reserved top row is known blank (left so by an insertion this renderer emitted), so the
    /// next insertion may write onto it instead of scrolling the blank into native history.
    inline_top_blank: bool,
    inline_history_chunking: bool,
}

impl Renderer {
    pub fn new(mode: RenderMode) -> Self {
        Self {
            mode,
            previous_surface: None,
            last_emitted_depth: None,
            compiler: AnsiCompiler::new(),
            live_region_height: 0,
            last_cursor_y: 0,
            last_cursor_x: 0,
            last_cursor_visible: None,
            last_cursor_desired: None,
            fullscreen_hidden_cursor_home: false,
            anchor: AnchorState::Invalid,
            last_terminal_size: None,
            total_frame_bytes: 0,
            total_commit_bytes: 0,
            total_insertion_bytes: 0,
            total_control_bytes: 0,
            anchor_resyncs: 0,
            history_insertions: 0,
            fast_insertions: 0,
            fallback_insertions: 0,
            last_insert_strategy: None,
            capture_damage: false,
            last_dirty_cells: Vec::new(),
            last_exact_changed: 0,
            last_frame_report: FrameReport::default(),
            physical_uncertain: false,
            owed_reanchor: false,
            pending_reanchor: None,
            inline_resize_policy: InlineResizePolicy::PreserveAbove,
            inline_resize_bottom_reservation: false,
            inline_full_height_anchor: false,
            inline_top_reserved: false,
            inline_top_blank: false,
            inline_history_chunking: false,
        }
    }

    /// Park the hidden fullscreen cursor at the top left of each emitted frame.
    /// This keeps its physical location independent of which cells were painted.
    /// Defaults to false. Inline anchors and visible cursors are unchanged.
    pub fn set_fullscreen_hidden_cursor_home(&mut self, enabled: bool) {
        if self.fullscreen_hidden_cursor_home != enabled {
            self.fullscreen_hidden_cursor_home = enabled;
            if self.mode == RenderMode::Fullscreen {
                self.last_cursor_visible = None;
            }
        }
    }

    /// Whether the last terminal write failed and the physical screen state is uncertain (the next
    /// frame will re-establish it). See [`Renderer::render`].
    pub fn physical_state_uncertain(&self) -> bool {
        self.physical_uncertain
    }

    /// Record a failed commit: the terminal may hold any prefix of the bytes that were attempted.
    /// Nothing can un-send them, so the honest response is to void every belief about the physical
    /// state and let the next frame re-establish it (RXIV Gate G3).
    fn poison_physical_state(&mut self) {
        self.inline_top_reserved = false;
        self.inline_top_blank = false;
        self.physical_uncertain = true;
        self.previous_surface = None;
        self.last_cursor_visible = None;
        self.last_cursor_desired = None;
        // The inline region is addressed by relative motion from a cursor row we no longer know:
        // it cannot be repaired in place, only abandoned.
        self.live_region_height = 0;
        self.last_cursor_y = 0;
        self.last_cursor_x = 0;
        // Any owed rewind was measured from that cursor too: it is void with it (#403).
        self.pending_reanchor = None;
    }

    /// Selects how an inline live region is re-established after a resize (#403). Takes effect
    /// from the next frame, clear, commit or insertion.
    pub fn set_inline_resize_policy(&mut self, policy: InlineResizePolicy) {
        self.inline_resize_policy = policy;
    }

    /// The current [`InlineResizePolicy`].
    pub fn inline_resize_policy(&self) -> InlineResizePolicy {
        self.inline_resize_policy
    }

    /// Opt in to one extra physical allocation row on a normal full-height inline reanchor.
    /// Disabled by default; changes only the next eligible reanchor allocation. The logical
    /// surface height stays unchanged. Startup, short frames, fullscreen and uncertain-write
    /// recovery retain their existing bytes. Earlier live images can remain in scrollback.
    pub fn set_inline_resize_bottom_reservation(&mut self, enabled: bool) {
        self.inline_resize_bottom_reservation = enabled;
    }

    /// Whether eligible inline resize allocations reserve the extra physical row.
    pub fn inline_resize_bottom_reservation(&self) -> bool {
        self.inline_resize_bottom_reservation
    }

    /// Establish maximal-height inline frames below a reserved top row.
    /// The extra physical line feed scrolls returned history away from the live frame,
    /// while the logical rewind keeps the scene at the same origin as history insertion.
    /// Short frames, fullscreen, one-row terminals and uncertain-write recovery keep
    /// their usual allocation.
    pub fn set_inline_full_height_anchor(&mut self, enabled: bool) {
        self.inline_full_height_anchor = enabled;
    }

    fn reserves_inline_top(&self, screen_rows: u16, live_rows: u16) -> bool {
        self.inline_full_height_anchor
            && self.mode == RenderMode::Inline
            && screen_rows > 1
            && live_rows == screen_rows - 1
            && !self.physical_uncertain
    }

    /// Allow large history insertions to reuse the spare rows above a stable
    /// inline viewport in fitting chunks. Off by default.
    pub fn set_inline_history_chunking(&mut self, enabled: bool) {
        self.inline_history_chunking = enabled;
    }

    /// Whether this renderer reclaims an inline region's rows across a resize (#403).
    fn reclaims_live_rows(&self) -> bool {
        self.mode == RenderMode::Inline
            && self.inline_resize_policy == InlineResizePolicy::ReclaimLiveRows
    }

    /// Whether the terminal geometry changed since the last frame landed: the live region's
    /// relative metadata then describes a screen the terminal has already resized (#403).
    fn geometry_changed_since_frame(&self, session: &TerminalSession) -> bool {
        self.last_terminal_size
            .is_some_and(|size| size != session.terminal_size())
    }

    /// Whether an inline live region (or an owed re-anchor) is outstanding across a resize, so
    /// clearing or committing must use the bounded erase (#403).
    fn resize_erase_due(&self, session: &TerminalSession) -> bool {
        self.reclaims_live_rows()
            && !self.physical_uncertain
            && (self.pending_reanchor.is_some()
                || (self.live_region_height > 0 && self.geometry_changed_since_frame(session)))
    }

    /// Issue #403: erases whatever of the live region a resize left on screen, without walking
    /// rows downward (on a shrunk screen that would scroll blank rows into scrollback) and
    /// without moving above the region's top (the terminal clamps the rewind at the screen
    /// top, and nothing committed lies between the cursor and the region's top). Leaves the
    /// cursor at the column-0 start of the erased area and returns `true`; returns `false`
    /// (emitting nothing) when no resize is outstanding, so the caller keeps its ordinary path.
    fn erase_live_after_resize(
        &self,
        tx: &mut TerminalTransaction<'_>,
        session: &TerminalSession,
    ) -> bool {
        if !self.resize_erase_due(session) {
            return false;
        }
        let rewind = match self.pending_reanchor {
            // A geometry change was already observed by a frame that failed without a byte:
            // the region's metadata is reset, the owed rewind is the only record of it.
            Some(pending) => pending.rewound_rows,
            None => self.last_cursor_y,
        };
        if rewind > 0 {
            write!(tx.buffer, "\x1b[{}A", rewind).ok();
        }
        tx.push(b"\r\x1b[J");
        true
    }

    /// The owner-thread panic hook wrote to the terminal behind the renderer's back (left the
    /// alternate screen, showed the cursor, reset SGR, ended the line). Void the picture of the
    /// screen exactly as a torn write does, so the next frame re-establishes it in full (#328).
    pub(crate) fn forget_physical_state_after_panic(&mut self) {
        self.poison_physical_state();
    }

    /// Coordinates of the cells changed by the most recent rendered frame.
    ///
    /// Empty unless [`Renderer::capture_damage`] was enabled for that frame.
    pub fn last_dirty_cells(&self) -> &[(u16, u16)] {
        &self.last_dirty_cells
    }

    /// Exact semantic changed-cell count of the most recent rendered frame
    /// (issue #47): the number of cells whose final state actually changed,
    /// distinct from the logical affected footprint ([`Renderer::last_dirty_cells`]
    /// / [`crate::RenderStats::dirty_cells`]) and from emitted bytes.
    pub fn last_exact_changed(&self) -> usize {
        self.last_exact_changed
    }

    /// Timing/accounting snapshot of the most recent live render.
    pub fn last_frame_report(&self) -> FrameReport {
        self.last_frame_report
    }

    /// Visible text of the most recently composed live frame, one `String` per
    /// row (issue #48 E-02): continuation cells collapsed, empty cells rendered
    /// as spaces, trailing blanks trimmed. Empty before the first render. Raw
    /// wire bytes remain available via the owning [`crate::Context`].
    pub fn last_frame_lines(&self) -> Vec<String> {
        self.previous_surface
            .as_ref()
            .map(Surface::to_visible_lines)
            .unwrap_or_default()
    }

    /// The resolved cell surface of the most recently composed live frame, or `None` before the
    /// first render. Carries the raw, un-quantized styles; [`crate::Context::frame_cell`] quantizes
    /// them to the frame's *emitted* color depth (see [`Renderer::last_emitted_depth`]) for a
    /// display-accurate readback.
    pub(crate) fn last_frame_surface(&self) -> Option<&Surface> {
        self.previous_surface.as_ref()
    }

    /// The color depth the most recently *committed* frame was emitted at, or `None` before the
    /// first successful render. Advanced only after a successful commit and alongside
    /// `previous_surface` (Gate F1), so it always corresponds to the surface
    /// [`Renderer::last_frame_surface`] returns. A readback of that frame must quantize with this —
    /// the depth actually on the wire — not a depth requested afterward (Gate F2).
    pub(crate) fn last_emitted_depth(&self) -> Option<crate::capability::ColorDepth> {
        self.last_emitted_depth
    }

    /// Marks the physical anchor as untrustworthy and discards diff state so the
    /// next frame fully re-establishes the live region.
    fn invalidate_anchor(&mut self, count_resync: bool) {
        self.inline_top_reserved = false;
        self.inline_top_blank = false;
        if count_resync {
            self.anchor_resyncs += 1;
        }
        self.anchor = AnchorState::Invalid;
        self.previous_surface = None;
        self.live_region_height = 0;
        self.last_cursor_x = 0;
        self.last_cursor_y = 0;
        self.last_cursor_visible = None;
        self.last_cursor_desired = None;
    }

    /// Detects terminal geometry changes and invalidates the physical anchor.
    /// Returns true if a re-anchor (as opposed to a first frame) is required.
    fn observe_geometry(&mut self, cols: u16, rows: u16) -> bool {
        if self.last_terminal_size == Some((cols, rows)) {
            return false;
        }
        let had_prior_state = self.last_terminal_size.is_some()
            && (self.previous_surface.is_some() || self.live_region_height > 0);
        if had_prior_state {
            // Capture where the old region physically is BEFORE the anchor is invalidated: the
            // cursor's row inside it is exactly how far its top lies above the cursor (#403).
            let rewound_rows = if self.mode == RenderMode::Inline && !self.physical_uncertain {
                self.last_cursor_y
            } else {
                0
            };
            self.pending_reanchor = Some(ReanchorReport {
                from: self.last_terminal_size.unwrap_or((cols, rows)),
                to: (cols, rows),
                previous_live_height: self.live_region_height,
                rewound_rows,
            });
        } else if let Some(pending) = &mut self.pending_reanchor {
            // A re-anchor still owed by a frame that failed to land: keep its rewind, retarget.
            pending.to = (cols, rows);
        }
        self.last_terminal_size = Some((cols, rows));
        self.invalidate_anchor(had_prior_state);
        had_prior_state
    }

    /// Renders a UI node tree onto the terminal.
    ///
    /// Returns `(affected_cells, total_cells, bytes_emitted, is_full_repaint,
    /// PaintContext)`. `affected_cells` is the logical affected footprint
    /// (`SurfaceDiff::logical_dirty_count`), **not** an exact state delta; see
    /// [`crate::SurfaceDiff`] and [`crate::RenderStats::dirty_cells`].
    pub fn render(
        &mut self,
        root: &mut Node,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<(usize, usize, usize, bool, crate::painter::PaintContext)> {
        if !session.is_tty {
            // Non-TTY / CI mode: suppress live interactive frames.
            self.last_frame_report = FrameReport::default();
            return Ok((0, 0, 0, false, crate::painter::PaintContext::default()));
        }

        let frame_start = Instant::now();
        let (term_cols, term_rows) = session.terminal_size();
        // Color quality is decided centrally from the session's capabilities.
        self.compiler.color_depth = session.color_depth();
        // A mid-session color-depth change (J1a's `gibson_set_color_depth`) must not
        // leave stale SGR on cells the RAW diff considers unchanged. Force an in-place
        // RESTYLE repaint — re-emit every content cell at the new depth — on the first
        // frame whose depth differs from what we last emitted. Gated on an existing
        // frame: the first frame is already a full repaint, and a resize (reanchor)
        // nulls `previous_surface`, so restyle collides with neither and never
        // reallocates Inline rows (which would ghost the old region H-1 rows below).
        let restyle = self.previous_surface.is_some()
            && self
                .last_emitted_depth
                .is_some_and(|d| d != self.compiler.color_depth);
        // `last_emitted_depth` is *physical-emission* state: it records the depth of the SGR now on
        // the terminal's cells, and it is advanced only AFTER a successful commit (alongside
        // `previous_surface`), never here. Advancing it before the write — as this once did — made
        // a FAILED depth-change write mark the new depth as emitted, so the retry computed
        // `restyle == false` and silently skipped the repaint, leaving stale old-depth SGR on
        // screen (Gate F1). On a failed commit the old value survives, so the retry restyles.
        let reanchor = self.observe_geometry(term_cols, term_rows) || self.owed_reanchor;
        let is_full_repaint = self.previous_surface.is_none();

        let max_inline_rows = term_rows.saturating_sub(1).max(1);
        let available_height = match self.mode {
            RenderMode::Fullscreen => term_rows,
            RenderMode::Inline => max_inline_rows,
        };

        // Terminal graphics adapter (kitty route): rewrite each pixel-image box to kitty
        // placeholder cells (pixels) or leave the fitted cells (fallback) BEFORE layout, so
        // the paint pass below sees the chosen cells. This queues the frame's graphics bytes,
        // drained into the transaction further down, ahead of the frame's cell bytes.
        let _route_report = session.adapt_graphics(root, false);

        // 1. Layout pass
        let rect = compute_layout(root, term_cols, available_height).map_err(io::Error::other)?;

        let surface_width = term_cols;
        let surface_height = match self.mode {
            RenderMode::Fullscreen => term_rows,
            RenderMode::Inline => rect.height.max(1).min(max_inline_rows),
        };
        let reserved_top = self.reserves_inline_top(term_rows, surface_height);
        let same_inline_height = surface_height == self.live_region_height;

        // 2. Paint pass into next surface
        let mut next_surface = Surface::new(surface_width, surface_height);
        let paint_ctx = paint(root, &mut next_surface);

        // 3. Diff pass. On a restyle, diff against a blank baseline so every content
        // cell is re-emitted at the new depth (the raw surface is unchanged, so a
        // normal diff would emit nothing); the region is erased first (below) so no
        // stale old-depth bytes survive.
        let diff = if restyle {
            compute_diff(None, &next_surface)
        } else {
            compute_diff(self.previous_surface.as_ref(), &next_surface)
        };
        // Issue #47: expose the exact semantic changed-cell scalar the diff
        // already computed, so a consumer need not rerun layout/paint/diff to
        // observe it. Updated on every render, including settled/empty frames.
        self.last_exact_changed = diff.exact_changed_cell_count();

        let total_cells = (surface_width as usize) * (surface_height as usize);
        // Report *logical* damage (runs + erase-to-EOL + cleared rows), not just
        // explicit run cells: a shrinking line erases real cells even when its
        // wire cost is one CSI K. Wire cost is returned separately as bytes.
        // A fullscreen resize invalidates the whole physical canvas, including
        // blank cells omitted by a fresh diff. Its clear addresses every cell.
        // RXIV Gate G3: after a failed (possibly torn) commit the canvas holds unknown content, so a
        // fullscreen recovery frame clears it exactly like a reanchor does.
        let recover = self.physical_uncertain;
        let clears_canvas = self.mode == RenderMode::Fullscreen && (reanchor || restyle || recover);
        let dirty_cells = if clears_canvas {
            total_cells
        } else {
            diff.logical_dirty_count()
        };
        if self.capture_damage {
            self.last_dirty_cells = if clears_canvas {
                (0..surface_height)
                    .flat_map(|y| (0..surface_width).map(move |x| (x, y)))
                    .collect()
            } else {
                diff.logical_dirty_cells()
            };
        } else {
            self.last_dirty_cells.clear();
        }

        // Cursor visibility/position are part of physical truth: an unchanged
        // framebuffer does not imply "nothing needs emitting".
        let desired_visible = paint_ctx.cursor_position.is_some();
        let cursor_state_changed = self.last_cursor_visible != Some(desired_visible)
            || self.last_cursor_desired != paint_ctx.cursor_position;

        if diff.is_empty() && !is_full_repaint && !cursor_state_changed {
            self.last_frame_report = FrameReport {
                exact_changed_cells: self.last_exact_changed,
                affected_cells: 0,
                total_cells,
                bytes_emitted: 0,
                full_repaint: false,
                generation_duration: frame_start.elapsed(),
                write_duration: Duration::ZERO,
                reanchor: None,
            };
            return Ok((0, total_cells, 0, false, paint_ctx));
        }

        // 4. ANSI compilation and execution (single transaction — NOT atomic I/O, see Gate G3)
        // Snapshot the emission state this frame is about to advance, so a failure that delivered
        // ZERO bytes can restore it exactly (the terminal is then provably unchanged).
        let pre_frame = (
            self.compiler.cursor_x,
            self.compiler.cursor_y,
            self.compiler.current_style,
            self.last_cursor_x,
            self.last_cursor_y,
            self.live_region_height,
        );
        let mut tx = TerminalTransaction::new(writer, session.sync_updates());
        tx.begin();
        // Graphics bytes (uploads with their eviction deletes, resize deletes, then virtual
        // placements) ride ahead of this frame's cell bytes, inside the same transaction
        // (design section 7). Empty unless a pixel box changed this frame.
        tx.push(&session.take_graphics());

        match self.mode {
            RenderMode::Fullscreen => {
                // Home the *physical* cursor before compiling: the compiler's
                // relative motion is meaningless unless the real cursor is where
                // the compiler thinks it is. Without this, each frame drifts by
                // the previous frame's final cursor and eventually scrolls.
                tx.push(b"\x1b[H");
                if clears_canvas {
                    // Fresh diffs elide default blanks. After a resize those
                    // blanks can contain reflowed old content; establish the
                    // blank baseline inside this same transaction. A recovery
                    // frame also re-enables auto-wrap, which a torn frame may
                    // have left off (RXIV review finding 5).
                    if recover {
                        tx.push(b"\x1b[?7h");
                    }
                    tx.push(b"\x1b[0m\x1b[2J");
                    self.compiler.current_style = Style::default();
                }
                self.compiler.reset_cursor(0, 0);
                let bytes = self.compiler.compile(&diff);
                tx.push(&bytes);

                if let Some((cx, cy)) = paint_ctx.cursor_position {
                    self.compiler.move_to(cx, cy, &mut tx.buffer);
                    self.last_cursor_x = cx;
                    self.last_cursor_y = cy;
                    if let Some(cmd) = session.show_cursor() {
                        tx.push(cmd);
                    }
                } else {
                    if let Some(cmd) = session.hide_cursor() {
                        tx.push(cmd);
                    }
                    if self.fullscreen_hidden_cursor_home {
                        tx.push(b"\x1b[H");
                        self.compiler.reset_cursor(0, 0);
                        self.last_cursor_x = 0;
                        self.last_cursor_y = 0;
                    }
                }
            }
            RenderMode::Inline => {
                if recover {
                    // The torn region is abandoned to scrollback: reset SGR, step to a fresh line
                    // below wherever the cursor was left, erase everything beneath it, and
                    // allocate a new region there (the full-repaint path below).
                    tx.push(b"\x1b[?7h\x1b[0m\r\n\x1b[J");
                    self.compiler.current_style = Style::default();
                }
                if is_full_repaint {
                    if reanchor {
                        // Issue #403, `InlineResizePolicy::ReclaimLiveRows` only (the default
                        // `PreserveAbove` keeps v0.7.2's bytes): rewind to the old region's top
                        // first (the terminal clamps
                        // the move at the screen top), then erase to the end of the screen, so
                        // no stale live row survives above the new region. A recovery frame has
                        // already abandoned the torn region and stepped below it: no rewind.
                        let rewind = match self.pending_reanchor {
                            Some(p) if !recover && self.reclaims_live_rows() => p.rewound_rows,
                            _ => 0,
                        };
                        if rewind > 0 {
                            write!(tx.buffer, "\x1b[{}A", rewind).ok();
                        }
                        tx.push(b"\r\x1b[J");
                    }
                    // Reuse the spare-row allocation from local 78b72b2, but
                    // keep it independently opt-in rather than changing Reclaim
                    // defaults. A maximal normal reanchor scrolls the returned
                    // row into history; it never erases above the tracked region.
                    let extra_on_resize = !recover
                        && surface_height == max_inline_rows
                        && self.inline_resize_bottom_reservation
                        && reanchor;
                    let allocation_rows = if reserved_top || extra_on_resize {
                        surface_height
                    } else {
                        surface_height.saturating_sub(1)
                    };
                    if allocation_rows > 0 {
                        for _ in 0..allocation_rows {
                            tx.push(b"\r\n");
                        }
                    }
                    let rewind_rows = allocation_rows - u16::from(reserved_top);
                    if rewind_rows > 0 {
                        write!(tx.buffer, "\x1b[{}A", rewind_rows).ok();
                    }
                    tx.push(b"\r");
                    self.compiler.reset_cursor(0, 0);
                    self.last_cursor_y = 0;
                    self.last_cursor_x = 0;
                } else {
                    // Rewind cursor from last position back to row 0 of live region
                    if self.last_cursor_y > 0 {
                        write!(tx.buffer, "\x1b[{}A\r", self.last_cursor_y).ok();
                    } else {
                        tx.push(b"\r");
                    }
                    self.compiler.reset_cursor(0, 0);
                    if restyle {
                        // Depth changed mid-session: clear the live region from its top
                        // before repainting, so no cell keeps its old-depth SGR. No row
                        // (re)allocation here — the region already exists, so this never
                        // ghosts (unlike the first-frame `is_full_repaint` path).
                        tx.push(b"\x1b[J");
                    }

                    // If live region grew, emit newlines at bottom to allocate extra rows
                    if surface_height > self.live_region_height && self.live_region_height > 0 {
                        let extra = surface_height - self.live_region_height;
                        // NOTE: `CSI 0 B` is NOT a no-op in real terminals (0
                        // canonicalizes to 1), so only emit the move when there
                        // is a real distance to travel.
                        if self.live_region_height > 1 {
                            write!(tx.buffer, "\x1b[{}B", self.live_region_height - 1).ok();
                        }
                        for _ in 0..extra {
                            tx.push(b"\r\n");
                        }
                        write!(tx.buffer, "\x1b[{}A\r", surface_height - 1).ok();
                        self.compiler.reset_cursor(0, 0);
                    }
                }

                // Compile diff
                let bytes = self.compiler.compile(&diff);
                tx.push(&bytes);

                // Position cursor at widget request or park at bottom of live region
                if let Some((cx, cy)) = paint_ctx.cursor_position {
                    self.compiler.move_to(cx, cy, &mut tx.buffer);
                    self.last_cursor_x = cx;
                    self.last_cursor_y = cy;
                    if let Some(cmd) = session.show_cursor() {
                        tx.push(cmd);
                    }
                } else {
                    let bottom_y = surface_height.saturating_sub(1);
                    self.compiler.move_to(0, bottom_y, &mut tx.buffer);
                    self.last_cursor_x = 0;
                    self.last_cursor_y = bottom_y;
                    if let Some(cmd) = session.hide_cursor() {
                        tx.push(cmd);
                    }
                }

                self.live_region_height = surface_height;
            }
        }

        // Exact wire bytes, including the synchronized-update terminator that
        // `commit_counted` appends. Do not sample `buffer.len()` before committing.
        // Split CPU-side generation from the blocking write/flush (#64).
        let generation_duration = frame_start.elapsed();
        let write_start = Instant::now();
        let bytes_emitted = if tx.buffered_len() > 0 {
            match tx.commit_counted() {
                Ok(n) => n,
                Err(f) if f.is_certain_noop() => {
                    // Not one byte of this frame reached the writer: the screen is exactly what
                    // the renderer believes. Undo this frame's emission-state advance so a retry
                    // diffs in place (Gate F1's in-place restyle survives) — and if this frame was
                    // a re-anchor, the retry still owes its canvas reset (review finding 3).
                    self.owed_reanchor = reanchor;
                    (
                        self.compiler.cursor_x,
                        self.compiler.cursor_y,
                        self.compiler.current_style,
                        self.last_cursor_x,
                        self.last_cursor_y,
                        self.live_region_height,
                    ) = pre_frame;
                    return Err(f.error);
                }
                Err(f) => {
                    // A prefix (or an unconfirmed flush) may have reached the terminal (Gate G3):
                    // never claim it was left unchanged — void the physical belief so the next
                    // frame re-establishes the screen. Graphics residency is unknown too, so
                    // forget it; the recovery frame re-uploads (design section 8).
                    session.reset_graphics();
                    self.poison_physical_state();
                    return Err(f.error);
                }
            }
        } else {
            0
        };
        let write_duration = write_start.elapsed();

        self.last_frame_report = FrameReport {
            exact_changed_cells: self.last_exact_changed,
            affected_cells: dirty_cells,
            total_cells,
            bytes_emitted,
            full_repaint: is_full_repaint,
            generation_duration,
            write_duration,
            reanchor: if reanchor {
                self.pending_reanchor.take().map(|mut p| {
                    if recover || !self.reclaims_live_rows() {
                        p.rewound_rows = 0;
                    }
                    p
                })
            } else {
                None
            },
        };

        self.previous_surface = Some(next_surface);
        self.inline_top_reserved =
            reserved_top && (is_full_repaint || (self.inline_top_reserved && same_inline_height));
        self.inline_top_blank = self.inline_top_blank
            && self.inline_top_reserved
            && !is_full_repaint
            && same_inline_height;
        // The transaction committed: the frame's graphics uploads are now resident and its
        // placements recorded (design section 6, "resident = written").
        session.commit_graphics();
        self.physical_uncertain = false;
        self.owed_reanchor = false;
        // Physical-emission truth, advanced only now that the transaction committed: the cells on
        // screen carry this depth's SGR. A failed commit returns via `?` above and leaves the prior
        // value, so a retry re-detects the depth change and restyles (Gate F1).
        self.last_emitted_depth = Some(self.compiler.color_depth);
        self.last_cursor_visible = Some(desired_visible);
        self.last_cursor_desired = paint_ctx.cursor_position;
        self.anchor = AnchorState::Stable {
            cols: term_cols,
            rows: term_rows,
            live_height: surface_height,
        };
        self.total_frame_bytes += bytes_emitted as u64;

        Ok((
            dirty_cells,
            total_cells,
            bytes_emitted,
            is_full_repaint,
            paint_ctx,
        ))
    }

    /// Writes already-safe (engine-generated) lines to immutable scrollback,
    /// clearing the active live region first.
    fn write_committed_lines(
        &mut self,
        lines: &[&str],
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<usize> {
        if !session.is_tty {
            let mut bytes = 0usize;
            for line in lines {
                let clean = strip_ansi_escapes(line);
                writeln!(writer, "{}", clean)?;
                bytes += clean.len() + 1;
            }
            writer.flush()?;
            self.total_commit_bytes += bytes as u64;
            return Ok(bytes);
        }

        let mut tx = TerminalTransaction::new(writer, session.sync_updates());
        tx.begin();
        if self.physical_uncertain {
            // A previous write tore (Gate G3): the live region was abandoned, so start the
            // committed lines on a fresh, erased line with a known SGR state.
            tx.push(b"\x1b[?7h\x1b[0m\r\n\x1b[J");
            self.compiler.current_style = Style::default();
        }

        if self.erase_live_after_resize(&mut tx, session) {
            // A resize is outstanding (#403): the bounded erase already cleared the region.
        } else if self.live_region_height > 0 {
            if self.last_cursor_y > 0 {
                write!(tx.buffer, "\x1b[{}A\r", self.last_cursor_y).ok();
            } else {
                tx.push(b"\r");
            }

            for i in 0..self.live_region_height {
                tx.push(b"\x1b[K");
                if i + 1 < self.live_region_height {
                    tx.push(b"\r\n");
                }
            }

            if self.live_region_height > 1 {
                write!(tx.buffer, "\x1b[{}A\r", self.live_region_height - 1).ok();
            } else {
                tx.push(b"\r");
            }
        }

        for line in lines {
            tx.push(line.as_bytes());
            tx.push(b"\r\n");
        }

        let bytes = match tx.commit_counted() {
            Ok(n) => n,
            // Nothing reached the writer: the terminal is unchanged, the belief stays valid.
            Err(f) if f.is_certain_noop() => return Err(f.error),
            Err(f) => {
                // Possibly torn (Gate G3): void the physical belief before propagating.
                self.poison_physical_state();
                return Err(f.error);
            }
        };

        // Committing finalizes live state; the next live frame starts fresh. Any re-anchor a
        // resize made due is settled too: the region it would rewind over is gone (#403).
        self.invalidate_anchor(false);
        self.pending_reanchor = None;
        // INLINE: the lines landed on a fresh line with a known SGR state, so the physical position
        // is known again (a torn region before them stays abandoned in scrollback). FULLSCREEN: the
        // canvas is still uncertain — the next frame must re-establish it (review finding 4).
        if self.mode == RenderMode::Inline {
            self.physical_uncertain = false;
        }
        self.total_commit_bytes += bytes as u64;
        Ok(bytes)
    }

    /// Raw ANSI escape hatch. The caller is responsible for the safety and
    /// correctness of `text`; arbitrary OSC/DCS/CSI input is **not** sanitized.
    ///
    /// Use [`Renderer::commit_text`] or [`Renderer::commit_rich_text`] for
    /// structured output.
    pub fn commit_raw_ansi_unchecked(
        &mut self,
        text: &str,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<usize> {
        let lines: Vec<&str> = text.lines().collect();
        self.write_committed_lines(&lines, session, writer)
    }

    /// Safe, structured plain-text commit.
    ///
    /// Historically `Renderer::commit` was an alias for the **raw** escape hatch
    /// while `Context::commit` was safe text — the same name inverted its safety
    /// meaning depending on abstraction level. The raw alias has been removed;
    /// this now routes to [`Renderer::commit_text`].
    #[deprecated(note = "use `commit_text`, `commit_rich_text`, or `commit_node`")]
    pub fn commit(
        &mut self,
        text: &str,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<()> {
        self.commit_text(text, session, writer).map(|_| ())
    }

    /// Commits plain structured text to immutable scrollback, word-wrapped to the
    /// terminal width. For preformatted content use
    /// [`Renderer::commit_text_with_mode`].
    pub fn commit_text(
        &mut self,
        text: &str,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<usize> {
        self.commit_text_with_mode(text, WrapMode::WordWrap, session, writer)
    }

    /// Commits plain text to immutable scrollback with an explicit wrap policy
    /// (issue #45). `WrapMode::WordWrap` re-flows to the terminal width;
    /// `WrapMode::NoWrap` preserves the text **preformatted** — rendered at its
    /// natural column width (never clamped to the terminal), so aligned tables,
    /// diffs and ledgers keep their columns and no cells are silently dropped.
    /// Either way, control characters are neutralized at the cell-model boundary,
    /// so untrusted text cannot inject terminal control sequences.
    pub fn commit_text_with_mode(
        &mut self,
        text: &str,
        wrap: WrapMode,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<usize> {
        let (term_cols, _) = session.terminal_size();
        let render_width = wrap_render_width(text, wrap, term_cols);
        let mut node = Node::text_wrapped(text, Style::default(), wrap);
        node.layout_style.width = crate::node::Dimension::Length(render_width as f32);
        let lines = render_node_to_lines_with_depth(
            &mut node,
            session.is_tty,
            render_width,
            session.color_depth(),
        )?;
        let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
        self.write_committed_lines(&refs, session, writer)
    }

    /// Commits structured rich text to immutable scrollback, wrapped and aligned
    /// by the same layout engine used for live nodes.
    pub fn commit_rich_text(
        &mut self,
        rich: &RichText,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<usize> {
        let (term_cols, _) = session.terminal_size();
        let mut node = Node::rich_text_wrapped(rich.clone(), WrapMode::WordWrap);
        node.layout_style.width = crate::node::Dimension::Length(term_cols as f32);
        let lines = render_node_to_lines_with_depth(
            &mut node,
            session.is_tty,
            term_cols,
            session.color_depth(),
        )?;
        let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
        self.write_committed_lines(&refs, session, writer)
    }

    /// Commits a laid-out UI node tree directly to immutable scrollback.
    /// Serializes to styled ANSI for TTY or clean plain text with 0 escapes for non-TTY.
    pub fn commit_node(
        &mut self,
        node: &mut Node,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<usize> {
        let (term_cols, _) = session.terminal_size();
        let lines = render_node_to_lines_with_depth(
            node,
            session.is_tty,
            term_cols,
            session.color_depth(),
        )?;
        let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
        self.write_committed_lines(&refs, session, writer)
    }

    /// Inserts **raw** lines into native terminal scrollback ABOVE the active live
    /// region. The lines are treated as terminal byte streams: **no sanitization
    /// is performed**, so escape/OSC/CSI sequences in `lines` reach the terminal.
    ///
    /// This is the intentionally-ugly escape hatch. Prefer
    /// [`Renderer::insert_text_before_live`],
    /// [`Renderer::insert_rich_text_before_live`] or
    /// [`Renderer::insert_node_before_live`].
    ///
    /// Returns `(bytes, strategy)`. See [`InsertStrategy`] for the two mechanisms.
    pub fn insert_raw_lines_before_live_unchecked(
        &mut self,
        lines: &[&str],
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<(usize, InsertStrategy)> {
        self.insert_lines_before_live(lines, session, writer)
    }

    /// Inserts **safe** plain text into scrollback above the live region,
    /// word-wrapped to the terminal width. For preformatted content (aligned
    /// tables, diffs) use [`Renderer::insert_text_before_live_with_mode`].
    pub fn insert_text_before_live(
        &mut self,
        text: &str,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<(usize, InsertStrategy)> {
        self.insert_text_before_live_with_mode(text, WrapMode::WordWrap, session, writer)
    }

    /// Inserts **safe** plain text into scrollback above the live region with an
    /// explicit wrap policy (issue #45). `WrapMode::NoWrap` preserves the text
    /// preformatted at its natural column width (never clamped to the terminal),
    /// so aligned artifacts keep their columns and no cells are silently dropped;
    /// `WrapMode::WordWrap` re-flows to the terminal width. Control characters are
    /// neutralized at the cell-model boundary in both modes, so untrusted text
    /// cannot inject terminal controls.
    pub fn insert_text_before_live_with_mode(
        &mut self,
        text: &str,
        wrap: WrapMode,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<(usize, InsertStrategy)> {
        let (term_cols, _) = session.terminal_size();
        let render_width = wrap_render_width(text, wrap, term_cols);
        let mut node = Node::text_wrapped(text, Style::default(), wrap);
        node.layout_style.width = crate::node::Dimension::Length(render_width as f32);
        let lines = render_node_to_lines_with_depth(
            &mut node,
            session.is_tty,
            render_width,
            session.color_depth(),
        )?;
        let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
        self.insert_lines_before_live(&refs, session, writer)
    }

    /// Inserts **safe** rich text into scrollback above the live region, wrapped
    /// and aligned by the same layout engine used for live nodes.
    pub fn insert_rich_text_before_live(
        &mut self,
        rich: &RichText,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<(usize, InsertStrategy)> {
        let (term_cols, _) = session.terminal_size();
        let mut node = Node::rich_text_wrapped(rich.clone(), WrapMode::WordWrap);
        node.layout_style.width = crate::node::Dimension::Length(term_cols as f32);
        self.insert_node_before_live(&mut node, session, writer)
    }

    /// Shared insertion implementation. `lines` are engine-generated bytes.
    fn insert_lines_before_live(
        &mut self,
        lines: &[&str],
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<(usize, InsertStrategy)> {
        if !session.is_tty {
            let mut bytes = 0usize;
            for line in lines {
                let clean = strip_ansi_escapes(line);
                writeln!(writer, "{}", clean)?;
                bytes += clean.len() + 1;
            }
            writer.flush()?;
            self.history_insertions += 1;
            self.fast_insertions += 1;
            self.total_insertion_bytes += bytes as u64;
            self.last_insert_strategy = Some(InsertStrategy::InsertLineFastPath);
            return Ok((bytes, InsertStrategy::InsertLineFastPath));
        }

        if lines.is_empty() {
            return Ok((0, InsertStrategy::InsertLineFastPath));
        }

        let (term_cols, term_rows) = session.terminal_size();
        let spare_rows = usize::from(term_rows.saturating_sub(self.live_region_height));

        // A preformatted (NoWrap, issue #45) line wider than the terminal
        // soft-wraps into extra physical rows that the one-row-per-line `CSI L`
        // fast path cannot account for, which would drift the live region below.
        // Force the always-correct repaint fallback for those. (WordWrap/CharWrap
        // content is bounded to the terminal width, so this never fires for them.)
        let any_line_exceeds_width = lines
            .iter()
            .any(|l| UnicodeWidthStr::width(strip_ansi_escapes(l).as_str()) > term_cols as usize);

        // The fast path relies on trustworthy relative cursor/region state and on
        // `CSI L` actually being supported. Unknown capability is NOT treated as
        // supported: we fall back to the always-correct repaint path.
        let anchor_stable = matches!(self.anchor, AnchorState::Stable { .. });
        let chunking_enabled = self.inline_history_chunking && self.mode == RenderMode::Inline;
        // Every batch in opt-in mode needs a current physical viewport, even
        // when it would fit in one insertion. Leave the legacy path unchanged.
        let current_viewport = self.anchor
            == (AnchorState::Stable {
                cols: term_cols,
                rows: term_rows,
                live_height: self.live_region_height,
            })
            && self.last_cursor_y < self.live_region_height;
        // Issue #403: a resize the region has not been re-established after. The preserved live
        // framebuffer has the old geometry, so it is not replayed: the region is erased (bounded)
        // and the next frame allocates a fresh one below the inserted lines.
        let resized = self.resize_erase_due(session);
        let reserved_top = self.reserves_inline_top(term_rows, self.live_region_height);
        let rotate_reserved_top = reserved_top && self.inline_top_reserved && current_viewport;
        // Overwrite (never scroll out) a reserved top row this renderer left blank.
        let reuse_blank_top = reserved_top && self.inline_top_blank && current_viewport && !resized;
        let use_fast = !resized
            && (!reserved_top || rotate_reserved_top)
            && self.live_region_height > 0
            && anchor_stable
            && session.insert_line_supported()
            && spare_rows > 0
            && (!chunking_enabled || current_viewport)
            && (lines.len() <= spare_rows || chunking_enabled)
            && !any_line_exceeds_width
            && self.previous_surface.is_some();

        let mut tx = TerminalTransaction::new(writer, session.sync_updates());
        tx.begin();
        let strategy;
        if self.physical_uncertain {
            // A previous write tore (Gate G3): the fast path is already off (no trusted previous
            // surface); begin the fallback on a fresh, erased line with a known SGR state.
            tx.push(b"\x1b[?7h\x1b[0m\r\n\x1b[J");
            self.compiler.current_style = Style::default();
        }

        if !use_fast {
            // == RepaintFallback Strategy ==
            // Always correct: erase from region top down, print history, repaint
            // the preserved live framebuffer, then restore exact cursor state.
            strategy = InsertStrategy::RepaintFallback;

            if resized {
                let erased = self.erase_live_after_resize(&mut tx, session);
                debug_assert!(erased, "`resized` implies an outstanding bounded erase");
            } else if self.live_region_height > 0 {
                let up = self.last_cursor_y + u16::from(reuse_blank_top);
                if up > 0 {
                    write!(tx.buffer, "\x1b[{}A\r", up).ok();
                } else {
                    tx.push(b"\r");
                }
                tx.push(b"\x1b[J");
            }

            for line in lines {
                tx.push(line.as_bytes());
                tx.push(b"\r\n");
            }

            if resized {
                // Not replayed: the next frame re-establishes the region at the new geometry.
            } else if let Some(prev) = self.previous_surface.clone() {
                if reserved_top {
                    for _ in 0..self.live_region_height {
                        tx.push(b"\r\n");
                    }
                    if self.live_region_height > 1 {
                        write!(tx.buffer, "\x1b[{}A\r", self.live_region_height - 1).ok();
                    }
                }
                // current cursor row is now region row 0
                self.compiler.reset_cursor(0, 0);
                let diff = compute_diff(None, &prev);
                let bytes = self.compiler.compile(&diff);
                tx.push(&bytes);

                // Restore the exact requested cursor position/visibility.
                if self.last_cursor_visible == Some(true) {
                    self.compiler
                        .move_to(self.last_cursor_x, self.last_cursor_y, &mut tx.buffer);
                    if let Some(cmd) = session.show_cursor() {
                        tx.push(cmd);
                    }
                } else {
                    let bottom_y = prev.height.saturating_sub(1);
                    self.compiler.move_to(0, bottom_y, &mut tx.buffer);
                    if let Some(cmd) = session.hide_cursor() {
                        tx.push(cmd);
                    }
                }
                // previous_surface is preserved: the next diff render emits zero bytes.
            }
        } else {
            // == InsertLineFastPath Strategy ==
            // Insert M blank lines at the region top with CSI L, so the existing
            // live framebuffer is never repainted.
            strategy = InsertStrategy::InsertLineFastPath;

            let mut rest = lines;
            if reuse_blank_top {
                let up = self.last_cursor_y + 1;
                write!(tx.buffer, "\x1b[{up}A\r\x1b[2K").ok();
                tx.push(lines[0].as_bytes());
                write!(tx.buffer, "\r\x1b[{up}B").ok();
                if self.last_cursor_x > 0 {
                    write!(tx.buffer, "\x1b[{}C", self.last_cursor_x).ok();
                }
                rest = &lines[1..];
            }
            for chunk in rest.chunks(spare_rows) {
                let rows = chunk.len() as u16;
                // Shift the viewport as needed, using only the spare rows.
                if self.last_cursor_y < self.live_region_height - 1 {
                    write!(
                        tx.buffer,
                        "\x1b[{}B",
                        self.live_region_height - 1 - self.last_cursor_y
                    )
                    .ok();
                }
                for _ in chunk {
                    tx.push(b"\r\n");
                }
                write!(tx.buffer, "\x1b[{}A\r", rows + self.live_region_height - 1).ok();
                write!(tx.buffer, "\x1b[{}L", rows).ok();
                for line in chunk {
                    tx.push(line.as_bytes());
                    tx.push(b"\r\n");
                }

                // Restore the relative cursor before the next chunk or final flush.
                if self.last_cursor_y > 0 {
                    write!(tx.buffer, "\x1b[{}B", self.last_cursor_y).ok();
                }
                if self.last_cursor_x > 0 {
                    write!(tx.buffer, "\x1b[{}C", self.last_cursor_x).ok();
                }
            }

            if rotate_reserved_top {
                // The last inserted line is on the reserved top row. Scroll it
                // into history, then insert a blank row above the existing
                // viewport to restore every live cell and its cursor.
                let to_bottom = self.live_region_height - 1 - self.last_cursor_y;
                if to_bottom > 0 {
                    write!(tx.buffer, "\x1b[{to_bottom}B").ok();
                }
                write!(
                    tx.buffer,
                    "\r\n\x1b[{}A\x1b[1L\x1b[{}B",
                    self.live_region_height,
                    self.last_cursor_y + 1
                )
                .ok();
                if self.last_cursor_x > 0 {
                    write!(tx.buffer, "\x1b[{}C", self.last_cursor_x).ok();
                }
            }
        }

        let bytes = match tx.commit_counted() {
            Ok(n) => n,
            // Nothing reached the writer: the terminal is unchanged, the belief stays valid.
            Err(f) if f.is_certain_noop() => return Err(f.error),
            Err(f) => {
                // Possibly torn (Gate G3): void the physical belief before propagating.
                self.poison_physical_state();
                return Err(f.error);
            }
        };
        // A successful INLINE insertion re-establishes a known cursor position (Gate G3); a
        // fullscreen canvas stays uncertain until a frame re-establishes it (review finding 4).
        if self.mode == RenderMode::Inline {
            self.physical_uncertain = false;
            self.inline_top_reserved = reserved_top && current_viewport && !resized;
            // Rotation (fast path) and the reserved replay (fallback) both end with a blank top row.
            self.inline_top_blank = self.inline_top_reserved
                && (rotate_reserved_top || strategy == InsertStrategy::RepaintFallback);
        }
        if resized {
            // The region was erased, not replayed: the next frame starts a fresh one (#403).
            self.invalidate_anchor(false);
            self.pending_reanchor = None;
        }

        self.history_insertions += 1;
        self.total_insertion_bytes += bytes as u64;
        self.last_insert_strategy = Some(strategy);
        match strategy {
            InsertStrategy::InsertLineFastPath => self.fast_insertions += 1,
            InsertStrategy::RepaintFallback => self.fallback_insertions += 1,
        }

        Ok((bytes, strategy))
    }

    /// Inserts a laid-out UI node tree into immutable scrollback ABOVE the active live region.
    pub fn insert_node_before_live(
        &mut self,
        node: &mut Node,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<(usize, InsertStrategy)> {
        let (term_cols, _) = session.terminal_size();
        let lines = render_node_to_lines_with_depth(
            node,
            session.is_tty,
            term_cols,
            session.color_depth(),
        )?;
        let line_refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
        self.insert_lines_before_live(&line_refs, session, writer)
    }

    /// Clears the live region from the terminal without leaving artifacts.
    /// Returns the number of bytes emitted.
    pub fn clear_live_region(
        &mut self,
        session: &mut TerminalSession,
        writer: &mut dyn Write,
    ) -> io::Result<usize> {
        let resized = self.resize_erase_due(session);
        if !session.is_tty || (self.live_region_height == 0 && !resized) {
            return Ok(0);
        }

        let mut tx = TerminalTransaction::new(writer, session.sync_updates());
        tx.begin();
        if resized {
            let erased = self.erase_live_after_resize(&mut tx, session);
            debug_assert!(erased, "`resized` implies an outstanding bounded erase");
        } else {
            if self.last_cursor_y > 0 {
                write!(tx.buffer, "\x1b[{}A\r", self.last_cursor_y).ok();
            } else {
                tx.push(b"\r");
            }

            for i in 0..self.live_region_height {
                tx.push(b"\x1b[K");
                if i + 1 < self.live_region_height {
                    tx.push(b"\r\n");
                }
            }

            if self.live_region_height > 1 {
                write!(tx.buffer, "\x1b[{}A\r", self.live_region_height - 1).ok();
            } else {
                tx.push(b"\r");
            }
        }

        let bytes = match tx.commit_counted() {
            Ok(n) => n,
            // Nothing reached the writer: the terminal is unchanged, the belief stays valid.
            Err(f) if f.is_certain_noop() => return Err(f.error),
            Err(f) => {
                // Possibly torn (Gate G3): void the physical belief before propagating.
                self.poison_physical_state();
                return Err(f.error);
            }
        };

        self.invalidate_anchor(false);
        self.pending_reanchor = None;
        self.total_control_bytes += bytes as u64;
        Ok(bytes)
    }
}

/// Strips ANSI CSI / SGR escape sequences from a string to yield clean plain text.
///
/// This exists only to render *already engine-generated* escape sequences back
/// to readable text for non-TTY logs. It is explicitly **not** a sanitizer for
/// untrusted input: arbitrary OSC/DCS/CSI must not be passed to the raw API.
pub fn strip_ansi_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_escape = false;
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '\x1b' {
            in_escape = true;
            // Handle CSI and OSC introducers; OSC is terminated by BEL or ST.
            if chars.peek() == Some(&'[') {
                chars.next();
            } else if chars.peek() == Some(&']') {
                chars.next();
                for c in chars.by_ref() {
                    if c == '\x07' {
                        break;
                    }
                    if c == '\x1b' {
                        if chars.peek() == Some(&'\\') {
                            chars.next();
                        }
                        break;
                    }
                }
                in_escape = false;
            }
            continue;
        }
        if in_escape {
            // SGR and CSI codes terminate on letters ('a'..='z', 'A'..='Z', '@', '~', etc.)
            if c.is_ascii_alphabetic() || c == '~' || c == '@' {
                in_escape = false;
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// Render width for a wrap policy (issue #45): `WordWrap` wraps to the terminal
/// width; `NoWrap` uses the content's widest line so preformatted rows are never
/// clipped, and never narrower than the terminal.
fn wrap_render_width(text: &str, wrap: WrapMode, term_cols: u16) -> u16 {
    match wrap {
        // Wrapping modes fit within the terminal width.
        WrapMode::WordWrap | WrapMode::CharWrap => term_cols.max(1),
        // Preformatted: render at the content's widest line so nothing is
        // clipped, and never narrower than the terminal.
        WrapMode::NoWrap => text
            .split('\n')
            .map(|line| UnicodeWidthStr::width(line) as u16)
            .max()
            .unwrap_or(0)
            .max(term_cols)
            .max(1),
    }
}

/// Renders a UI node to lines of text.
/// If `is_tty` is true, renders styled ANSI lines.
/// If `is_tty` is false, renders plain UTF-8 text with ZERO escape codes.
pub fn render_node_to_lines(node: &mut Node, is_tty: bool, width: u16) -> io::Result<Vec<String>> {
    render_node_to_lines_with_depth(
        node,
        is_tty,
        width,
        crate::capability::ColorDepth::TrueColor,
    )
}

/// Like [`render_node_to_lines`], but quantizes styles for `depth` so scrollback
/// output obeys the same color ladder as live frames.
pub fn render_node_to_lines_with_depth(
    node: &mut Node,
    is_tty: bool,
    width: u16,
    depth: crate::capability::ColorDepth,
) -> io::Result<Vec<String>> {
    use crate::capability::quantize_style;
    let rect = compute_layout(node, width, 0).map_err(io::Error::other)?;
    let height = rect.height.max(1);
    let mut surface = Surface::new(width, height);
    paint(node, &mut surface);

    let mut lines = Vec::with_capacity(height as usize);

    for y in 0..height {
        if is_tty {
            let mut line_str = String::new();
            let mut cur_style = Style::default();
            let mut last_col = 0;
            for x in 0..width {
                if let Some(c) = surface.get(x, y) {
                    if (!c.glyph.is_empty() && c.glyph.grapheme.as_str() != " ")
                        || !c.style.is_default()
                    {
                        last_col = x + 1;
                    }
                }
            }

            for x in 0..last_col {
                if let Some(cell) = surface.get(x, y) {
                    if cell.is_continuation {
                        continue;
                    }
                    let style = quantize_style(cell.style, depth);
                    if style != cur_style {
                        if !cur_style.is_default() {
                            line_str.push_str("\x1b[0m");
                        }
                        if !style.is_default() {
                            style.write_sgr(&mut line_str);
                        }
                        cur_style = style;
                    }
                    if cell.glyph.is_empty() {
                        line_str.push(' ');
                    } else {
                        line_str.push_str(cell.glyph.grapheme.as_str());
                    }
                }
            }
            if !cur_style.is_default() {
                line_str.push_str("\x1b[0m");
            }
            lines.push(line_str);
        } else {
            let mut line_str = String::new();
            let mut last_col = 0;
            for x in 0..width {
                if let Some(c) = surface.get(x, y) {
                    if !c.glyph.is_empty() && c.glyph.grapheme.as_str() != " " {
                        last_col = x + 1;
                    }
                }
            }
            for x in 0..last_col {
                if let Some(cell) = surface.get(x, y) {
                    if cell.is_continuation {
                        continue;
                    }
                    if cell.glyph.is_empty() {
                        line_str.push(' ');
                    } else {
                        line_str.push_str(cell.glyph.grapheme.as_str());
                    }
                }
            }
            lines.push(line_str);
        }
    }

    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::Style;
    use crate::node::Node;

    #[test]
    fn test_observe_geometry_invalidates_only_on_change() {
        let mut r = Renderer::new(RenderMode::Inline);
        assert!(!r.observe_geometry(80, 24));
        // Simulate a prior frame having established state.
        r.previous_surface = Some(Surface::new(80, 3));
        r.live_region_height = 3;
        r.anchor = AnchorState::Stable {
            cols: 80,
            rows: 24,
            live_height: 3,
        };
        assert!(r.observe_geometry(40, 12));
        assert_eq!(r.anchor, AnchorState::Invalid);
        assert_eq!(r.anchor_resyncs, 1);
        // Same size again: no further resync.
        assert!(!r.observe_geometry(40, 12));
        assert_eq!(r.anchor_resyncs, 1);
    }

    #[test]
    fn test_non_tty_render_emits_nothing() {
        let mut session = TerminalSession::new().unwrap();
        session.is_tty = false;
        let mut renderer = Renderer::new(RenderMode::Inline);
        let mut root = Node::col().child(Node::text("x", Style::default()));
        let (_d, _t, bytes, _f, _p) = renderer
            .render(&mut root, &mut session, &mut Vec::new())
            .unwrap();
        assert_eq!(bytes, 0);
    }
}
