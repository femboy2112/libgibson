//! Measured physical window metrics for the kitty living-stage seam
//! (`femboy2112/libgibson#146`).
//!
//! The pre-existing kitty route is **cell-space only**: a pixel-image box is placed onto a
//! grid of placeholder cells and the terminal scales the resident image to that grid. To fit
//! an approved body into the *measured* viewport with the right aspect ratio, the adapter also
//! needs the window's pixel size and the pixels-per-cell it implies. [`PhysicalMetrics`] carries
//! exactly that, measured once per frame from the terminal (`crossterm::terminal::window_size`)
//! and pushed onto the adapter, **separately** from the legacy cell geometry the layout pass
//! already uses — the two are never conflated.
//!
//! Metrics are *pulled*, never guessed. A terminal that does not report pixel dimensions (many
//! do not: `window_size` may return zero width/height, or fail outright) yields a **degenerate**
//! metric; the adapter then declines physical placement for a keyed body and keeps its truthful
//! cell fallback rather than inventing a rectangle (issue #146's "truthful fallback").

/// The measured physical geometry of the terminal window for one frame.
///
/// All three pairs are carried verbatim as measured; no axis is ever back-filled from another.
/// Any zero axis marks the metric [`degenerate`](Self::is_degenerate): pixel-space placement is
/// not possible and callers fall back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct PhysicalMetrics {
    /// Window size in pixels, `(width, height)`. `(0, 0)` — or a zero on either axis — when the
    /// terminal does not report a pixel size.
    pub win_px: (u16, u16),
    /// Window size in cells, `(columns, rows)` — the same grid the layout pass measures, kept
    /// here only to derive [`cell_px`](Self::cell_px); placement math never uses it as layout.
    pub win_cells: (u16, u16),
    /// Pixels per cell, `(width, height)`, floored from `win_px / win_cells`. `(0, 0)` — or a
    /// zero on either axis — when either input axis is zero, which is what makes the whole
    /// metric degenerate.
    pub cell_px: (u16, u16),
}

impl PhysicalMetrics {
    /// Builds metrics from a measured window size: pixel size and cell size as the terminal
    /// reported them (`crossterm::terminal::WindowSize` gives `width`/`height` in px and
    /// `columns`/`rows` in cells). `cell_px` is `win_px / win_cells` floored, with a zero
    /// divisor guarded to `0` so a terminal that reports cells but no pixels (or the reverse)
    /// yields a degenerate metric instead of panicking.
    pub fn from_window_size(win_px: (u16, u16), win_cells: (u16, u16)) -> Self {
        // `checked_div` yields `None` on a zero divisor (a terminal that reports no cell grid),
        // which we floor to `0` — that zero axis is exactly what marks the metric degenerate.
        let cell_w = win_px.0.checked_div(win_cells.0).unwrap_or(0);
        let cell_h = win_px.1.checked_div(win_cells.1).unwrap_or(0);
        Self {
            win_px,
            win_cells,
            cell_px: (cell_w, cell_h),
        }
    }

    /// Whether this metric cannot support pixel-space placement: any pixel, cell, or
    /// pixels-per-cell axis is zero. The adapter keeps a keyed body on its cell fallback
    /// (`BoxFallback::NoMetrics`) rather than place against a degenerate rectangle.
    pub fn is_degenerate(&self) -> bool {
        self.win_px.0 == 0
            || self.win_px.1 == 0
            || self.win_cells.0 == 0
            || self.win_cells.1 == 0
            || self.cell_px.0 == 0
            || self.cell_px.1 == 0
    }
}
