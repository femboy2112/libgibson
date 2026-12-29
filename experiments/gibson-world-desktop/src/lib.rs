//! Opt-in experimental desktop loop and shell for the Gibson World forcing fixture.
//!
//! The `x11` feature is isolated in this package. The caller owns all application
//! state, protocol, and action validation. The shell paints the fixture's named
//! regions from the existing semantic tree and reports only painted action keys.
pub use gibson;
use gibson::ui::{Control, Element};
use std::time::Duration;

#[cfg(all(feature = "x11", target_os = "linux"))]
mod native;
#[cfg(all(feature = "x11", target_os = "linux"))]
pub use native::run;

/// Application source for one window. Polling may collect existing nonblocking
/// receiver events. A false result keeps the current frame and hit map.
pub trait DesktopWorld {
    type Action: Clone + 'static;

    fn title(&self) -> &str;
    fn tree(&self, wide: bool) -> Element<Self::Action>;
    fn apply(&mut self, action: Self::Action) -> Control;

    fn high_contrast(&self) -> bool {
        false
    }

    fn poll_interval(&self) -> Option<Duration> {
        None
    }

    fn poll(&mut self) -> bool {
        false
    }
}
