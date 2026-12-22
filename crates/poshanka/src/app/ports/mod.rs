//! The loop's ports for real: the overlay on Wayland (also waiting on the stop signal and
//! the feed's wakeup), the feed script's channel, and the provider's command on a thread.

use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Receiver;

use poshanka_core::feed::drain_wakeup;
use poshanka_core::{FeedSignal, ProviderSpec};
use poshanka_wayland::{Overlay, Scale, Scene};
use tracing::warn;

use crate::error::Error;
use crate::screens::stack::ProviderAction;
use crate::ui::{Display, Feed, Provider, Wake};

#[cfg(test)]
mod tests;

/// The overlay, waiting also on the stop signal and the feed's wakeup.
pub struct WaylandDisplay {
    overlay: Overlay,
    stop: Option<OwnedFd>,
    wakeup: Option<UnixStream>,
}

impl WaylandDisplay {
    /// `overlay`, stopping when `stop` is readable and waking when `wakeup` is.
    pub fn new(overlay: Overlay, stop: Option<OwnedFd>, wakeup: Option<UnixStream>) -> Self {
        Self {
            overlay,
            stop,
            wakeup,
        }
    }

    /// Takes the overlay down.
    pub fn close(self) {
        self.overlay.close();
    }
}

impl Display for WaylandDisplay {
    fn show(&mut self, scene: Scene) {
        self.overlay.show(scene);
    }

    fn scales(&self) -> Vec<Scale> {
        self.overlay.scales()
    }

    fn hide(&mut self) {
        self.overlay.hide();
    }

    fn wait(&mut self) -> Result<Wake, Error> {
        let mut fds = Vec::new();
        if let Some(stop) = self.stop.as_ref() {
            fds.push(stop.as_fd());
        }
        if let Some(wakeup) = self.wakeup.as_ref() {
            fds.push(wakeup.as_fd());
        }
        let readable = self.overlay.wait(&fds)?;
        Ok(Wake {
            stop: self.stop.is_some() && readable[0],
            events: self.overlay.events(),
            rescaled: self.overlay.rescaled(),
        })
    }
}

/// The feed script's signals, with the socket that wakes the loop for them.
pub struct ChannelFeed {
    inner: Option<(UnixStream, Receiver<FeedSignal>)>,
}

impl ChannelFeed {
    /// The feed on `inner` (the wakeup socket and the channel), or none.
    pub fn new(inner: Option<(UnixStream, Receiver<FeedSignal>)>) -> Self {
        Self { inner }
    }
}

impl Feed for ChannelFeed {
    fn take(&mut self) -> Vec<FeedSignal> {
        let Some((wakeup, rx)) = self.inner.as_mut() else {
            return Vec::new();
        };
        drain_wakeup(wakeup);
        rx.try_iter().collect()
    }
}

/// `[provider].command`, run on a thread of its own so a slow or hung command never
/// blocks the loop.
pub struct CommandProvider {
    spec: ProviderSpec,
}

impl CommandProvider {
    /// The provider of `spec`.
    pub fn new(spec: ProviderSpec) -> Self {
        Self { spec }
    }
}

impl Provider for CommandProvider {
    fn send(&mut self, action: ProviderAction) {
        let spec = self.spec.clone();
        std::thread::spawn(move || run_action(&spec, action));
    }
}

/// Runs `action` with `spec`'s command, logging a failure.
fn run_action(spec: &ProviderSpec, action: ProviderAction) {
    let (id, result) = match action {
        ProviderAction::Close(id) => (id, poshanka_core::close(spec, id)),
        ProviderAction::Activate(id) => (id, poshanka_core::activate(spec, id, None)),
        ProviderAction::Input(id, kind) => (id, poshanka_core::input(spec, id, kind)),
    };
    if let Err(err) = result {
        warn!(id, %err, "provider command failed");
    }
}
