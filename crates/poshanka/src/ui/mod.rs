//! The loop over its ports: it waits on the display (the compositor, the stop signal, the
//! feed), hands gestures to the stack and sends what they ask to the provider, takes in
//! the feed's news, and shows the stack again when it changed. Each port has a real
//! implementation in `app` and a fake in `testing`.

use poshanka_core::{FeedSignal, NotificationView};
use poshanka_gui_ui::CardStyle;
use poshanka_wayland::{Event, Scale, Scene};
use tracing::info;

use crate::error::Error;
use crate::screens::stack::{ProviderAction, StackScreen, view, view_model};

#[cfg(test)]
mod tests;

/// Resolves the effective [`CardStyle`] for a notification, and reacts to a
/// provider `reload` event by re-reading whatever config/theme backs it.
pub trait StyleSource {
    /// Resolve the merged style for `notification` (app/urgency overrides applied).
    fn style_for(&mut self, notification: &NotificationView) -> CardStyle;

    /// Re-read config/theme from disk after a provider `reload` event.
    ///
    /// Implementations should log and keep the previous style on failure
    /// rather than propagating an error into the loop.
    fn reload(&mut self);
}

/// What woke the loop.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Wake {
    /// poshanka should stop.
    pub stop: bool,
    /// Gestures on the shown stack.
    pub events: Vec<Event>,
    /// A surface's scale changed: the stack should be drawn again.
    pub rescaled: bool,
}

/// Where the stack is shown, and what the loop waits on.
pub trait Display {
    /// Shows `scene`.
    fn show(&mut self, scene: Scene);
    /// The scales the stack should be drawn at.
    fn scales(&self) -> Vec<Scale>;
    /// Shows nothing.
    fn hide(&mut self);
    /// Waits until something happens: the compositor, the stop signal, or the feed.
    ///
    /// # Errors
    ///
    /// When the display fails; the loop ends with it.
    fn wait(&mut self) -> Result<Wake, Error>;
}

/// The provider's feed.
pub trait Feed {
    /// What the feed sent since the last call, oldest first.
    fn take(&mut self) -> Vec<FeedSignal>;
}

/// The provider's commands.
pub trait Provider {
    /// Sends `action` without waiting for it.
    fn send(&mut self, action: ProviderAction);
}

/// The loop's ports.
pub struct Ports<'a> {
    /// Where the stack is shown.
    pub display: &'a mut dyn Display,
    /// The provider's feed.
    pub feed: &'a mut dyn Feed,
    /// The provider's commands.
    pub provider: &'a mut dyn Provider,
    /// Each notification's style.
    pub styles: &'a mut dyn StyleSource,
}

/// Shows `screen` until the display says to stop (`Ok`) or fails.
///
/// # Errors
///
/// The display's.
pub fn run(screen: &mut StackScreen, ports: Ports<'_>) -> Result<(), Error> {
    let Ports {
        display,
        feed,
        provider,
        styles,
    } = ports;
    take_feed(screen, feed, styles);
    draw(screen, display, styles);
    loop {
        let wake = display.wait()?;
        if wake.stop {
            info!("stopping");
            return Ok(());
        }
        for event in wake.events {
            if let Some(action) = screen.gesture(event) {
                provider.send(action);
            }
        }
        if take_feed(screen, feed, styles) || wake.rescaled {
            draw(screen, display, styles);
        }
    }
}

/// Takes in the feed's news; whether anything came.
fn take_feed(screen: &mut StackScreen, feed: &mut dyn Feed, styles: &mut dyn StyleSource) -> bool {
    let signals = feed.take();
    let changed = !signals.is_empty();
    for signal in signals {
        match signal {
            FeedSignal::Items(items) => {
                screen.replace(items);
                info!(count = screen.notifications().len(), "feed update");
            }
            FeedSignal::Reload => {
                info!("feed reload event");
                styles.reload();
            }
        }
    }
    changed
}

fn draw(screen: &mut StackScreen, display: &mut dyn Display, styles: &mut dyn StyleSource) {
    match view::draw(&view_model::build(screen, styles), &display.scales()) {
        Some(drawn) => {
            screen.laid_out(drawn.rows);
            display.show(drawn.scene);
        }
        None => {
            screen.laid_out(Vec::new());
            display.hide();
        }
    }
}
