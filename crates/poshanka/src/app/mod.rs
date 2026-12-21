//! Starting poshanka's stack: the provider's first `list`, the feed script on its thread,
//! the overlay, and the real ports the loop runs on; the exit code says how it ended.

mod ports;
mod style;

use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc;

use poshanka_core::{FeedSignal, NotificationView, ProviderSpec, fetch_list, spawn_feed_exec};
use poshanka_wayland::{Corner, Overlay, OverlaySpec};
use tracing::{info, warn};

use crate::error::Error;
use crate::screens::stack::StackScreen;
use crate::settings::Settings;
use crate::theme;
use crate::ui::{self, Ports};
use ports::{ChannelFeed, CommandProvider, WaylandDisplay};
use style::OverrideStyleSource;

/// Runs the stack with `settings` (read from `config_path`) until `stop` is readable.
pub fn run(settings: &Settings, config_path: &Path, stop: Option<OwnedFd>) -> ExitCode {
    let mut provider = ProviderSpec::from(&settings.subscriber);
    if let Some(exec) = provider.exec.as_ref() {
        provider.exec = Some(
            theme::resolve_path(config_path, exec)
                .to_string_lossy()
                .into_owned(),
        );
    }

    let mut styles = match OverrideStyleSource::load(config_path) {
        Ok(source) => source,
        Err(err) => {
            tracing::error!(%err, path = %config_path.display(), "failed to load override style source");
            return ExitCode::from(1);
        }
    };

    match start(settings, provider, &mut styles, stop) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(%err, "subscriber session ended with an error");
            ExitCode::from(1)
        }
    }
}

fn start(
    settings: &Settings,
    provider: ProviderSpec,
    styles: &mut OverrideStyleSource,
    stop: Option<OwnedFd>,
) -> Result<(), Error> {
    let initial = initial_list(&provider);

    let (mut feed, wakeup) = match provider.exec.clone() {
        Some(exec) => {
            let wakeup_error = |source| Error::Io {
                path: std::path::PathBuf::from("wakeup-socketpair"),
                source,
            };
            let (wakeup_tx, wakeup_rx) = UnixStream::pair().map_err(wakeup_error)?;
            // The feed's side is drained until empty; it must be non-blocking or the
            // last read of each round blocks forever, stalling the loop.
            wakeup_rx.set_nonblocking(true).map_err(wakeup_error)?;
            let polled = wakeup_rx.try_clone().map_err(wakeup_error)?;
            let (tx, rx) = mpsc::sync_channel::<FeedSignal>(64);
            let _feed_thread = spawn_feed_exec(exec, tx, wakeup_tx);
            (ChannelFeed::new(Some((wakeup_rx, rx))), Some(polled))
        }
        None => (ChannelFeed::new(None), None),
    };

    let spec = &settings.subscriber;
    let corner = Corner::parse(&spec.anchor);
    let overlay = Overlay::connect(OverlaySpec {
        corner,
        margin: spec.margin,
        layer: spec.layer.clone(),
        output: spec.output.clone(),
    })?;
    let mut display = WaylandDisplay::new(overlay, stop, wakeup);

    let mut screen = StackScreen::new(corner, spec.stack_gap);
    screen.replace(initial);
    let result = ui::run(
        &mut screen,
        Ports {
            display: &mut display,
            feed: &mut feed,
            provider: &mut CommandProvider::new(provider),
            styles,
        },
    );
    display.close();
    result
}

/// The provider's `list`, when it has a command; nothing when that fails.
fn initial_list(provider: &ProviderSpec) -> Vec<NotificationView> {
    if provider.command.is_none() {
        return Vec::new();
    }
    match fetch_list(provider) {
        Ok(items) => {
            info!(count = items.len(), "initial provider list");
            items
        }
        Err(err) => {
            warn!(%err, "initial provider list failed");
            Vec::new()
        }
    }
}
