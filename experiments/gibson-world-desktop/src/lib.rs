//! Opt-in experimental desktop loop and CPU renderer for semantic Gibson worlds.
//!
//! The `x11` feature is isolated in this package. The caller owns all application
//! state, protocol, and action validation. The shell paints the semantic tree
//! and reports action keys from its current presentation.
pub use gibson;
#[cfg(feature = "software")]
pub mod software;
use gibson::ui::{Control, Element};
use std::time::Duration;

#[cfg(all(feature = "x11", target_os = "linux"))]
mod native;
#[cfg(all(feature = "x11", target_os = "linux"))]
pub use native::run;

/// Requested initial native view. Window dimensions are expressed in logical
/// units; the platform remains free to enforce its own window constraints.
pub struct WindowSpec {
    pub title: String,
    pub width: u32,
    pub height: u32,
}

impl WindowSpec {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: 1160,
            height: 700,
        }
    }
}

/// Geometry of one view in device-independent units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowViewport {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

/// Thread-safe notification that queued application input is ready to poll.
#[derive(Clone)]
pub struct Wake(std::sync::Arc<dyn Fn() + Send + Sync>);

impl Wake {
    pub fn notify(&self) {
        (self.0)();
    }
}

/// Application source shared by independent native views. Polling may collect
/// existing nonblocking receiver events. A false result retains current frames.
pub trait DesktopWorld {
    type Action: Clone + 'static;

    fn title(&self) -> &str;
    fn tree(&self, wide: bool) -> Element<Self::Action>;
    fn apply(&mut self, action: Self::Action) -> Control;

    fn high_contrast(&self) -> bool {
        false
    }

    fn initial_windows(&self) -> Vec<WindowSpec> {
        vec![WindowSpec::new(self.title())]
    }

    /// A stable, host-assigned identity (one-based declaration order) and
    /// current viewport are supplied for each projection.
    fn tree_for_window(&self, _window: u64, viewport: WindowViewport) -> Element<Self::Action> {
        self.tree(viewport.width >= 760 && viewport.height >= 430)
    }

    /// Continue using the single application action route. Callers may scope
    /// projection-only behavior by window identity.
    fn apply_from_window(&mut self, _window: u64, action: Self::Action) -> Control {
        self.apply(action)
    }

    #[cfg(feature = "software")]
    fn palette(&self) -> software::Palette {
        if self.high_contrast() {
            software::Palette::high_contrast()
        } else {
            software::Palette::default()
        }
    }

    /// Connect an existing producer without starting a polling timer.
    fn connect_wake(&mut self, _wake: Wake) {}

    fn poll_interval(&self) -> Option<Duration> {
        None
    }

    fn poll(&mut self) -> bool {
        false
    }
}
