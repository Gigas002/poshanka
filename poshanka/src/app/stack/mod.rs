//! The card stack: the provider's notifications painted into cards, composed into one
//! image and shown on the overlay; clicks and touches on a card sent back to the provider.

use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;

use libposhanka::feed::drain_wakeup;
use libposhanka::{
    FeedSignal, IconRef, NotificationState, NotificationView, ProviderSpec, RawIconData,
    SubscriberSpec, fetch_list, spawn_feed_exec,
};
use poshanka_gui_ui::{
    Card, CardRow, CardStyle, FontContext, Frame, RenderError, StackedFrame, compose_stack,
    paint_card,
};
use poshanka_wayland::{Button, Corner, Event, Image, Overlay, OverlaySpec};
use tracing::{info, warn};

use crate::error::Error;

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

/// Provider feed wired into the poll loop (wakeup fd + parsed signal channel).
struct FeedHandle {
    wakeup: UnixStream,
    rx: mpsc::Receiver<FeedSignal>,
}

/// What the stack runs with: the provider, the placement, each notification's style, and
/// the descriptor that ends it.
pub struct SubscriberRun {
    /// The provider's script and command.
    pub provider: ProviderSpec,
    /// Where the stack goes.
    pub stack: SubscriberSpec,
    /// Each notification's style.
    pub style_source: Box<dyn StyleSource>,
    /// Becomes readable when poshanka should stop (the signal pipe); `run` then
    /// returns `Ok`.
    pub stop: Option<OwnedFd>,
}

/// Runs the card stack with an optional provider feed and initial `list` sync.
///
/// # Errors
///
/// The overlay's, or a failure to set up the feed's wakeup socket.
pub fn run(run: SubscriberRun) -> Result<(), Error> {
    let mut initial: Vec<NotificationView> = Vec::new();

    if run.provider.command.is_some() {
        match fetch_list(&run.provider) {
            Ok(items) => {
                info!(count = items.len(), "initial provider list");
                initial = items;
            }
            Err(err) => {
                warn!(%err, "initial provider list failed");
            }
        }
    }

    let feed = if let Some(exec) = run.provider.exec.clone() {
        let wakeup_error = |source| Error::Io {
            path: std::path::PathBuf::from("wakeup-socketpair"),
            source,
        };
        let (wakeup_tx, wakeup_rx) = UnixStream::pair().map_err(wakeup_error)?;
        // `drain_wakeup` drains this side in a loop until empty; it must be
        // non-blocking or the last read on each cycle blocks forever waiting
        // for a byte that may never come, stalling the whole event loop.
        wakeup_rx.set_nonblocking(true).map_err(wakeup_error)?;
        let (tx, rx) = mpsc::sync_channel::<FeedSignal>(64);
        let _feed_thread = spawn_feed_exec(exec, tx, wakeup_tx);
        Some(FeedHandle {
            wakeup: wakeup_rx,
            rx,
        })
    } else {
        None
    };

    run_overlay(
        run.stack,
        initial,
        feed,
        run.style_source,
        run.provider,
        run.stop,
    )
}

/// Shows the stack until `stop` becomes readable (`Ok`), the compositor connection
/// closes, or an unrecoverable protocol error occurs.
fn run_overlay(
    stack_spec: SubscriberSpec,
    initial: Vec<NotificationView>,
    feed: Option<FeedHandle>,
    style_source: Box<dyn StyleSource>,
    provider: ProviderSpec,
    stop: Option<OwnedFd>,
) -> Result<(), Error> {
    let corner = Corner::parse(&stack_spec.anchor);
    let mut overlay = Overlay::connect(OverlaySpec {
        corner,
        margin: stack_spec.margin,
        layer: stack_spec.layer.clone(),
        output: stack_spec.output.clone(),
    })?;

    let mut notifications = NotificationState::default();
    notifications.replace(initial);
    let mut state = Stack {
        corner,
        gap: stack_spec.stack_gap,
        notifications,
        feed,
        style_source,
        provider,
        card_rows: Vec::new(),
    };

    state.drain_feed();
    state.sync(&mut overlay);
    let result = loop {
        let mut fds = Vec::new();
        if let Some(stop) = stop.as_ref() {
            fds.push(stop.as_fd());
        }
        if let Some(feed) = state.feed.as_ref() {
            fds.push(feed.wakeup.as_fd());
        }
        let readable = match overlay.wait(&fds) {
            Ok(readable) => readable,
            Err(err) => break Err(err.into()),
        };
        if stop.is_some() && readable[0] {
            info!("stopping");
            break Ok(());
        }
        for event in overlay.events() {
            state.handle(event);
        }
        if state.drain_feed() {
            state.sync(&mut overlay);
        }
    };
    overlay.close();
    result
}

struct Stack {
    corner: Corner,
    gap: u32,
    notifications: NotificationState,
    feed: Option<FeedHandle>,
    style_source: Box<dyn StyleSource>,
    /// `[provider].command` wiring used to fire non-blocking `close` /
    /// `activate` / `input` calls in response to pointer and touch gestures.
    provider: ProviderSpec,
    /// Per-card extents within the composed stack image, from the most recent
    /// [`Stack::sync`] — shared by every output surface.
    card_rows: Vec<CardRow>,
}

impl Stack {
    /// Takes in what the feed sent; whether anything changed.
    fn drain_feed(&mut self) -> bool {
        let Some(feed) = self.feed.as_mut() else {
            return false;
        };
        drain_wakeup(&mut feed.wakeup);

        let mut changed = false;
        while let Ok(signal) = feed.rx.try_recv() {
            changed = true;
            match signal {
                FeedSignal::Items(items) => {
                    self.notifications.replace(items);
                    info!(count = self.notifications.len(), "feed update");
                }
                FeedSignal::Reload => {
                    info!("feed reload event");
                    self.style_source.reload();
                }
            }
        }
        changed
    }

    /// Resolve the notification `id` (if any) whose card contains `pos`, in
    /// the composed stack image's local coordinates.
    fn card_at(&self, pos: (f64, f64)) -> Option<u32> {
        let (x, y) = pos;
        if x < 0.0 || y < 0.0 {
            return None;
        }
        self.card_rows
            .iter()
            .find(|row| {
                x >= f64::from(row.x_start)
                    && x < f64::from(row.x_end)
                    && y >= f64::from(row.y_start)
                    && y < f64::from(row.y_end)
            })
            .map(|row| row.id)
    }

    /// Render every visible notification, compose them into one stack image,
    /// and show it (or take the overlay down when there are none).
    fn sync(&mut self, overlay: &mut Overlay) {
        let items: Vec<NotificationView> = self.notifications.items().to_vec();

        let mut rendered: Vec<StackedFrame> = Vec::with_capacity(items.len());
        for view in &items {
            let style = self.style_source.style_for(view);
            match render_frame(&style, view) {
                Ok(frame) => rendered.push(StackedFrame {
                    id: view.id,
                    frame,
                    margin: style.margin,
                }),
                Err(err) => {
                    warn!(id = view.id, %err, "failed to render notification card; skipping");
                }
            }
        }

        if rendered.is_empty() {
            self.card_rows.clear();
            overlay.hide();
            return;
        }

        // Bottom-anchored corners put the first (provider-order) card
        // nearest the screen edge — i.e. painted last (bottommost) in the
        // composed image.
        if !self.corner.is_top() {
            rendered.reverse();
        }

        let (composed, rows) = compose_stack(&rendered, self.gap, self.corner.is_right());
        self.card_rows = rows;
        overlay.show(Image {
            width: composed.width,
            height: composed.height,
            stride: composed.stride,
            data: composed.data,
        });
    }

    fn handle(&self, event: Event) {
        match event {
            Event::Click { button, x, y } => {
                if let Some(id) = self.card_at((x, y)) {
                    self.handle_pointer_click(id, button);
                }
            }
            Event::Touch { x, y } => {
                if let Some(id) = self.card_at((x, y)) {
                    self.handle_touch_down(id);
                }
            }
        }
    }

    /// Layer B — whole-card shortcut for a primary-button click: `activate`
    /// when the notification advertises actions, otherwise `close`.
    fn handle_pointer_click(&self, id: u32, button: Button) {
        match button {
            Button::Left => {
                let has_actions = self
                    .notifications
                    .items()
                    .iter()
                    .any(|item| item.id == id && item.has_actions);
                if has_actions {
                    self.spawn_provider_command(ProviderAction::Activate(id));
                } else {
                    self.spawn_provider_command(ProviderAction::Close(id));
                }
            }
            Button::Right => self.spawn_provider_command(ProviderAction::Input(id, "button_right")),
            Button::Middle => {
                self.spawn_provider_command(ProviderAction::Input(id, "button_middle"));
            }
        }
    }

    /// Layer A — report a touch tap as a generic `input` gesture; notred
    /// resolves `on_touch` (or default policy) from its own config.
    fn handle_touch_down(&self, id: u32) {
        self.spawn_provider_command(ProviderAction::Input(id, "touch"));
    }

    /// Fire a `[provider].command` mutation on a dedicated thread so a slow
    /// or hung provider CLI never blocks the poll loop.
    fn spawn_provider_command(&self, action: ProviderAction) {
        let provider = self.provider.clone();
        std::thread::spawn(move || {
            let (id, result) = match action {
                ProviderAction::Close(id) => (id, libposhanka::close(&provider, id)),
                ProviderAction::Activate(id) => (id, libposhanka::activate(&provider, id, None)),
                ProviderAction::Input(id, kind) => (id, libposhanka::input(&provider, id, kind)),
            };
            if let Err(err) = result {
                warn!(id, %err, "provider command failed");
            }
        });
    }
}

/// A gesture-triggered `[provider].command` mutation, dispatched off the
/// loop's thread by [`Stack::spawn_provider_command`].
enum ProviderAction {
    /// Layer B whole-card shortcut: dismiss a notification without actions.
    Close(u32),
    /// Layer B whole-card shortcut: `activate` without a key. notred runs the
    /// `default` action, or dismisses a notification that offers none.
    Activate(u32),
    /// Layer A gesture report: `button_left` | `button_middle` | `button_right` | `touch`.
    Input(u32, &'static str),
}

fn render_frame(style: &CardStyle, notification: &NotificationView) -> Result<Frame, RenderError> {
    let font = FontContext::new(&style.font_name, style.font_size)?;
    paint_card(style, &card(notification), &font)
}

/// What `notification`'s card shows.
fn card(notification: &NotificationView) -> Card {
    Card {
        id: notification.id,
        app_id: notification.app_id.clone(),
        summary: notification.summary.clone(),
        body: notification.body.clone(),
        body_markup: notification.body_markup,
        icon: notification.icon.as_ref().map(icon),
        progress: notification.progress,
        desktop_entry: notification.desktop_entry.clone(),
    }
}

fn icon(icon: &IconRef) -> poshanka_gui_ui::IconRef {
    poshanka_gui_ui::IconRef {
        name: icon.name.clone(),
        path: icon.path.clone(),
        raw: icon
            .raw
            .as_ref()
            .map(|raw: &RawIconData| poshanka_gui_ui::RawIconData {
                width: raw.width,
                height: raw.height,
                rowstride: raw.rowstride,
                has_alpha: raw.has_alpha,
                bits_per_sample: raw.bits_per_sample,
                channels: raw.channels,
                data_base64: raw.data_base64.clone(),
            }),
    }
}
