//! Opt-in experimental desktop loop and CPU renderer for semantic Gibson worlds.
//!
//! The `x11` feature is isolated in this package. The caller owns all application
//! state, protocol, and action validation. The shell paints the semantic tree
//! and reports action keys from its current presentation.
pub use gibson;
#[cfg(feature = "software")]
pub mod software;
use gibson::ui::native::NativeViewportScroll;
use gibson::ui::{Control, Element, Key};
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

    /// Take a one-shot keyboard focus request for the next draw. Return it
    /// once, for example with `pending_focus.take()`. The window must already
    /// have OS focus and the control must be eligible and painted in the new
    /// frame. An unavailable target is skipped, and focusing it emits no action.
    /// After a transfer, Enter and Space repeats wait for a fresh press of that key.
    fn take_focus_request(&mut self) -> Option<Key> {
        None
    }

    /// Map wheel or focused Page-key movement to the app's usual presentation
    /// action. Use the proposed position for the next tree. The shell never
    /// moves focus or stores the application's viewport position itself.
    fn scroll_action(&self, _scroll: NativeViewportScroll) -> Option<Self::Action> {
        None
    }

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

    #[cfg(feature = "software")]
    fn heading_style(&self) -> software::HeadingStyle {
        software::HeadingStyle::Standard
    }

    fn poll_interval(&self) -> Option<Duration> {
        None
    }

    fn poll(&mut self) -> bool {
        false
    }
}
