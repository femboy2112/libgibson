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

    #[cfg(feature = "software")]
    fn palette(&self) -> software::Palette {
        if self.high_contrast() {
            software::Palette::high_contrast()
        } else {
            software::Palette::default()
        }
    }

    fn poll_interval(&self) -> Option<Duration> {
        None
    }

    fn poll(&mut self) -> bool {
        false
    }
}
