//! `zwlr_layer_shell_v1` overlay: one Wayland surface **per output** (or a
//! single named output when `[layer].output` is set), holding the whole
//! notification stack composed into one buffer.
//!
//! On every feed update, all visible cards are painted independently (via
//! [`poshanka_gui_ui::paint_card`]) and then composed top-to-bottom into a
//! single stack image (see [`poshanka_gui_ui::compose_stack`]); each output's surface
//! is resized/repainted to that composed image. Per-card hit-testing for
//! pointer/touch gestures is done against the composed image's recorded
//! per-card extents ([`poshanka_gui_ui::CardRow`]), not against separate surfaces.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;

use rustix::event::{PollFd, PollFlags, poll};
use tracing::{debug, info, warn};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_surface, wl_touch,
};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

mod anchor;

use anchor::Corner;
use poshanka_gui_ui::{
    Card, CardRow, CardStyle, FontContext, Frame, RenderError, StackedFrame, compose_stack,
    paint_card,
};

use crate::error::PoshankaError;
use crate::feed::{self, FeedSignal, NotificationState, ProviderSpec};
use crate::model::{IconRef, NotificationView, RawIconData, SubscriberSpec};

/// Linux input event codes for pointer buttons (`linux/input-event-codes.h`).
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

/// Resolves the effective [`CardStyle`] for a notification, and reacts to a
/// provider `reload` event by re-reading whatever config/theme backs it.
///
/// `libposhanka` never parses TOML or reads config paths (see
/// ARCHITECTURE.md §1.1) — the `poshanka` binary implements this trait to
/// apply theme + override-fragment merging over `app_id` / urgency.
pub trait StyleSource {
    /// Resolve the merged style for `notification` (app/urgency overrides applied).
    fn style_for(&mut self, notification: &NotificationView) -> CardStyle;

    /// Re-read config/theme from disk after a provider `reload` event.
    ///
    /// Implementations should log and keep the previous style on failure
    /// rather than propagating an error into the Wayland loop.
    fn reload(&mut self);
}

/// Provider feed wired into the Wayland poll loop (wakeup fd + parsed signal channel).
pub struct FeedHandle {
    /// Readable when signals are waiting.
    pub wakeup: UnixStream,
    /// The signals.
    pub rx: mpsc::Receiver<FeedSignal>,
}

/// Runs the notification card stack until `stop` becomes readable (`Ok`),
/// the compositor connection closes, or an unrecoverable protocol error
/// occurs.
pub fn run_overlay(
    stack_spec: SubscriberSpec,
    initial: Vec<NotificationView>,
    feed: Option<FeedHandle>,
    style_source: Box<dyn StyleSource>,
    provider: ProviderSpec,
    stop: Option<OwnedFd>,
) -> Result<(), PoshankaError> {
    let conn = Connection::connect_to_env()?;
    let display = conn.display();
    let mut event_queue = conn.new_event_queue();
    let qh = event_queue.handle();

    display.get_registry(&qh, ());

    let mut notifications = NotificationState::default();
    notifications.replace(initial);

    let mut state = AppState {
        running: true,
        corner: Corner::parse(&stack_spec.anchor),
        base_margin: stack_spec.margin,
        gap: stack_spec.stack_gap,
        layer: parse_layer(&stack_spec.layer),
        notifications,
        feed,
        style_source,
        provider,
        dirty: true,
        compositor: None,
        shm: None,
        layer_shell: None,
        seat: None,
        pointer: None,
        touch: None,
        pointer_pos: None,
        card_rows: Vec::new(),
        output_filter: stack_spec.output.clone(),
        outputs: HashMap::new(),
        stack_surfaces: HashMap::new(),
    };

    loop {
        event_queue
            .flush()
            .map_err(|e| PoshankaError::WaylandProtocol(format!("flush failed: {e}")))?;

        event_queue
            .dispatch_pending(&mut state)
            .map_err(|e| PoshankaError::WaylandProtocol(format!("dispatch failed: {e}")))?;

        if !state.running {
            break;
        }

        state.drain_feed();
        state.try_sync_stack(&qh);

        let Some(read_guard) = event_queue.prepare_read() else {
            continue;
        };

        let wayland_fd = read_guard.connection_fd();
        let mut pollfds = vec![PollFd::from_borrowed_fd(wayland_fd, PollFlags::IN)];
        if let Some(stop) = stop.as_ref() {
            pollfds.push(PollFd::from_borrowed_fd(stop.as_fd(), PollFlags::IN));
        }
        if let Some(feed) = state.feed.as_mut() {
            pollfds.push(PollFd::from_borrowed_fd(feed.wakeup.as_fd(), PollFlags::IN));
        }

        loop {
            match poll(&mut pollfds, None) {
                // A signal arrived (its handler may have made `stop` readable).
                Ok(0) | Err(rustix::io::Errno::INTR) => continue,
                Ok(_) => break,
                Err(e) => {
                    return Err(PoshankaError::WaylandProtocol(format!("poll failed: {e}")));
                }
            }
        }
        if stop.is_some() && !pollfds[1].revents().is_empty() {
            info!("stopping");
            break;
        }
        drop(pollfds);

        // `poll` may have woken us for the feed's wakeup fd alone, with nothing
        // to read on the Wayland socket; `read` reports that as `WouldBlock`,
        // not a protocol failure, since we only prepared the read speculatively.
        match read_guard.read() {
            Ok(_) => {}
            Err(wayland_client::backend::WaylandError::Io(e))
                if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => {
                return Err(PoshankaError::WaylandProtocol(format!("read failed: {e}")));
            }
        }

        event_queue
            .dispatch_pending(&mut state)
            .map_err(|e| PoshankaError::WaylandProtocol(format!("dispatch failed: {e}")))?;

        state.drain_feed();
        state.try_sync_stack(&qh);

        if !state.running {
            break;
        }
    }

    for (_, stack) in state.stack_surfaces.drain() {
        stack.destroy();
    }
    // Best effort: the connection may be what ended the loop.
    let _ = event_queue.flush();
    Ok(())
}

fn parse_layer(layer: &str) -> Layer {
    match layer.trim().to_ascii_lowercase().as_str() {
        "background" => Layer::Background,
        "bottom" => Layer::Bottom,
        "top" => Layer::Top,
        _ => Layer::Overlay,
    }
}

struct AppState {
    running: bool,
    corner: Corner,
    base_margin: u32,
    gap: u32,
    layer: Layer,
    notifications: NotificationState,
    feed: Option<FeedHandle>,
    style_source: Box<dyn StyleSource>,
    /// `[provider].command` wiring used to fire non-blocking `close` /
    /// `activate` / `input` calls in response to pointer and touch gestures.
    provider: ProviderSpec,
    /// Set whenever the notification list (or, on reload, its styling) may
    /// have changed and the surface stack needs re-syncing.
    dirty: bool,
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<ZwlrLayerShellV1>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    touch: Option<wl_touch::WlTouch>,
    /// Last known pointer position, in the focused surface's local
    /// coordinates (cleared on `Leave`). Since every output's surface shows
    /// the identical composed stack, only the position — not which output —
    /// is needed to resolve a card via [`AppState::card_at`].
    pointer_pos: Option<(f64, f64)>,
    /// Per-card extents within the composed stack image, from the most
    /// recent [`AppState::try_sync_stack`] — shared by every output surface.
    card_rows: Vec<CardRow>,
    /// `[layer].output` config: empty means "every connected output";
    /// otherwise the `wl_output` name to match (see [`OutputEntry`]).
    output_filter: String,
    /// Known `wl_output` globals, keyed by `wl_registry` name.
    outputs: HashMap<u32, OutputEntry>,
    /// Live per-output stack surfaces, keyed by `wl_registry` output name.
    stack_surfaces: HashMap<u32, StackSurface>,
}

/// A bound `wl_output` global and its name (from the `wl_output::Event::Name`
/// event, `wl_output` version ≥ 4), used to match `[layer].output`.
struct OutputEntry {
    output: wl_output::WlOutput,
    name: Option<String>,
}

/// One output's layer-shell surface and SHM buffer state, holding the whole
/// composed notification stack.
struct StackSurface {
    surface: wl_surface::WlSurface,
    layer_surface: ZwlrLayerSurfaceV1,
    /// Last size requested via `set_size` (awaiting or matching a configure).
    requested_size: (u32, u32),
    /// Sizes requested via `set_size` that no configure has answered yet,
    /// oldest first. A configure answering one of the older ones is stale:
    /// the answer to `requested_size` is still on its way.
    unanswered: Vec<(u32, u32)>,
    /// Whether at least one configure has been acked for `requested_size`.
    configured: bool,
    /// Frame content to paint once the next configure is acked.
    pending_frame: Option<Frame>,
    /// The frame last painted, repainted when the compositor configures the
    /// surface again without new content (sway sends a second configure
    /// right after a surface is first mapped).
    shown_frame: Option<Frame>,
    margin: (i32, i32, i32, i32),
    /// Backing file of the attached buffer, kept until the next paint.
    pool_file: Option<File>,
    /// The attached buffer; destroyed when the compositor releases it (see
    /// the `wl_buffer` dispatch) or with the surface.
    buffer: Option<wl_buffer::WlBuffer>,
}

impl AppState {
    fn drain_feed(&mut self) {
        let Some(feed) = self.feed.as_mut() else {
            return;
        };
        crate::feed::drain_wakeup(&mut feed.wakeup);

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
        if changed {
            self.dirty = true;
        }
    }

    fn globals_ready(&self) -> bool {
        self.compositor.is_some() && self.shm.is_some() && self.layer_shell.is_some()
    }

    /// Whether `entry` should get a card stack: every output when
    /// `[layer].output` is empty, otherwise only the output whose
    /// `wl_output::Event::Name` matches it exactly.
    fn output_matches(&self, entry: &OutputEntry) -> bool {
        if self.output_filter.is_empty() {
            return true;
        }
        entry.name.as_deref() == Some(self.output_filter.as_str())
    }

    /// `wl_registry` names of currently eligible outputs (see [`Self::output_matches`]).
    fn eligible_output_keys(&self) -> Vec<u32> {
        self.outputs
            .iter()
            .filter(|(_, entry)| self.output_matches(entry))
            .map(|(key, _)| *key)
            .collect()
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
    /// and sync that image (and each eligible output's surface) to match.
    fn try_sync_stack(&mut self, qh: &QueueHandle<Self>) {
        if !self.dirty || !self.globals_ready() {
            return;
        }
        self.dirty = false;

        let items: Vec<NotificationView> = self.notifications.items().to_vec();
        let output_keys = self.eligible_output_keys();
        let keep_keys: HashSet<u32> = output_keys.iter().copied().collect();

        let stale: Vec<u32> = self
            .stack_surfaces
            .keys()
            .copied()
            .filter(|key| !keep_keys.contains(key))
            .collect();
        for key in stale {
            if let Some(stack) = self.stack_surfaces.remove(&key) {
                stack.destroy();
            }
        }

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
            for (_, stack) in self.stack_surfaces.drain() {
                stack.destroy();
            }
            return;
        }

        // Bottom-anchored corners put the first (provider-order) card
        // nearest the screen edge — i.e. painted last (bottommost) in the
        // composed image — matching the old per-surface margin behavior.
        if !self.corner.is_top() {
            rendered.reverse();
        }

        let (composed, rows) = compose_stack(&rendered, self.gap, self.corner.is_right());
        self.card_rows = rows;

        let margin = self.corner.margins(self.base_margin, 0);

        // Bound checks in `globals_ready` guarantee these clones succeed.
        let compositor = self.compositor.clone().expect("compositor bound");
        let layer_shell = self.layer_shell.clone().expect("layer shell bound");
        let shm = self.shm.clone().expect("shm bound");

        for &output_key in &output_keys {
            let Some(output) = self.outputs.get(&output_key).map(|e| e.output.clone()) else {
                continue;
            };
            self.upsert_surface(
                qh,
                output_key,
                &output,
                composed.clone(),
                margin,
                &compositor,
                &layer_shell,
                &shm,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn upsert_surface(
        &mut self,
        qh: &QueueHandle<Self>,
        output_key: u32,
        output: &wl_output::WlOutput,
        frame: Frame,
        margin: (i32, i32, i32, i32),
        compositor: &wl_compositor::WlCompositor,
        layer_shell: &ZwlrLayerShellV1,
        shm: &wl_shm::WlShm,
    ) {
        if let Some(stack) = self.stack_surfaces.get_mut(&output_key) {
            let size_changed = stack.requested_size != (frame.width, frame.height);
            let margin_changed = stack.margin != margin;

            if margin_changed {
                stack.margin = margin;
                let (top, right, bottom, left) = margin;
                stack.layer_surface.set_margin(top, right, bottom, left);
            }

            if size_changed {
                stack.requested_size = (frame.width, frame.height);
                stack.unanswered.push(stack.requested_size);
                stack.configured = false;
                stack.layer_surface.set_size(frame.width, frame.height);
                stack.pending_frame = Some(frame);
                stack.surface.commit();
            } else if stack.configured {
                if let Err(err) = stack.paint_frame(shm, qh, &frame) {
                    warn!(output_key, %err, "failed to repaint notification stack");
                }
            } else {
                stack.pending_frame = Some(frame);
                if margin_changed {
                    stack.surface.commit();
                }
            }
            return;
        }

        let surface = compositor.create_surface(qh, output_key);
        let layer_surface = layer_shell.get_layer_surface(
            &surface,
            Some(output),
            self.layer,
            "poshanka".into(),
            qh,
            output_key,
        );

        layer_surface.set_anchor(self.corner.anchor_bits());
        let (top, right, bottom, left) = margin;
        layer_surface.set_margin(top, right, bottom, left);
        layer_surface.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer_surface.set_size(frame.width, frame.height);
        surface.commit();

        self.stack_surfaces.insert(
            output_key,
            StackSurface {
                surface,
                layer_surface,
                requested_size: (frame.width, frame.height),
                unanswered: vec![(frame.width, frame.height)],
                configured: false,
                pending_frame: Some(frame),
                shown_frame: None,
                margin,
                pool_file: None,
                buffer: None,
            },
        );
    }

    fn on_configure(
        &mut self,
        output_key: u32,
        layer_surface: &ZwlrLayerSurfaceV1,
        serial: u32,
        width: u32,
        height: u32,
        qh: &QueueHandle<Self>,
    ) {
        layer_surface.ack_configure(serial);

        let Some(shm) = self.shm.clone() else {
            return;
        };
        let Some(stack) = self.stack_surfaces.get_mut(&output_key) else {
            return;
        };

        let width = width.max(1);
        let height = height.max(1);

        // A configure answers the latest `set_size` it saw, and the ones
        // before it. While a newer size is still unanswered, keep the newest
        // frame for that answer instead of painting it at the wrong size.
        if let Some(pos) = stack.unanswered.iter().position(|&s| s == (width, height)) {
            stack.unanswered.drain(..=pos);
            if !stack.unanswered.is_empty() {
                debug!(
                    output_key,
                    width, height, "configure for an older size; waiting"
                );
                return;
            }
        }
        stack.unanswered.clear();
        stack.configured = true;

        let result = match stack
            .pending_frame
            .take()
            .or_else(|| stack.shown_frame.take())
        {
            Some(frame) if frame.width == width && frame.height == height => {
                stack.paint_frame(&shm, qh, &frame)
            }
            Some(frame) => {
                warn!(
                    output_key,
                    requested_w = frame.width,
                    requested_h = frame.height,
                    configured_w = width,
                    configured_h = height,
                    "compositor configured a different size than requested; using transparent fallback"
                );
                stack.paint_fallback(&shm, qh, width, height)
            }
            None => stack.paint_fallback(&shm, qh, width, height),
        };

        if let Err(err) = result {
            warn!(output_key, %err, "failed to paint notification stack");
        }
    }

    fn on_closed(&mut self, output_key: u32) {
        debug!(output_key, "layer surface closed by compositor");
        if let Some(stack) = self.stack_surfaces.remove(&output_key) {
            stack.destroy();
        }
        self.pointer_pos = None;
    }

    /// Layer B — whole-card shortcut for a primary-button click: `activate`
    /// when the notification advertises actions, otherwise `close`.
    fn handle_pointer_click(&self, id: u32, button: u32) {
        match button {
            BTN_LEFT => {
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
            BTN_RIGHT => self.spawn_provider_command(ProviderAction::Input(id, "button_right")),
            BTN_MIDDLE => self.spawn_provider_command(ProviderAction::Input(id, "button_middle")),
            _ => {}
        }
    }

    /// Layer A — report a touch tap as a generic `input` gesture; notred
    /// resolves `on_touch` (or default policy) from its own config.
    fn handle_touch_down(&self, id: u32) {
        self.spawn_provider_command(ProviderAction::Input(id, "touch"));
    }

    /// Fire a `[provider].command` mutation on a dedicated thread so a slow
    /// or hung provider CLI never blocks the Wayland poll loop.
    fn spawn_provider_command(&self, action: ProviderAction) {
        let provider = self.provider.clone();
        std::thread::spawn(move || {
            let (id, result) = match action {
                ProviderAction::Close(id) => (id, feed::close(&provider, id)),
                ProviderAction::Activate(id) => (id, feed::activate(&provider, id, None)),
                ProviderAction::Input(id, kind) => (id, feed::input(&provider, id, kind)),
            };
            if let Err(err) = result {
                warn!(id, %err, "provider command failed");
            }
        });
    }
}

/// A gesture-triggered `[provider].command` mutation, dispatched off the
/// Wayland thread by [`AppState::spawn_provider_command`].
enum ProviderAction {
    /// Layer B whole-card shortcut: dismiss a notification without actions.
    Close(u32),
    /// Layer B whole-card shortcut: `activate` without a key. notred runs the
    /// `default` action, or dismisses a notification that offers none.
    Activate(u32),
    /// Layer A gesture report: `button_left` | `button_middle` | `button_right` | `touch`.
    Input(u32, &'static str),
}

impl StackSurface {
    fn paint_frame(
        &mut self,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<AppState>,
        frame: &Frame,
    ) -> Result<(), PoshankaError> {
        self.write_buffer(
            shm,
            qh,
            frame.width,
            frame.height,
            frame.stride,
            &frame.data,
        )?;
        self.shown_frame = Some(frame.clone());
        Ok(())
    }

    /// Fully transparent buffer, used only if the compositor configures a
    /// size that doesn't match the composed stack image (rare).
    fn paint_fallback(
        &mut self,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<AppState>,
        width: u32,
        height: u32,
    ) -> Result<(), PoshankaError> {
        let stride = width.saturating_mul(4) as i32;
        let size = (stride as u64).saturating_mul(u64::from(height));
        let data = vec![0u8; size as usize];
        self.write_buffer(shm, qh, width, height, stride, &data)
    }

    fn write_buffer(
        &mut self,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<AppState>,
        width: u32,
        height: u32,
        stride: i32,
        data: &[u8],
    ) -> Result<(), PoshankaError> {
        let size = (stride as u64).saturating_mul(u64::from(height));

        // The previous buffer is destroyed when the compositor releases it.
        self.buffer.take();
        self.pool_file.take();

        let mut file = tempfile::tempfile_in("/dev/shm").map_err(|source| PoshankaError::Io {
            path: std::path::PathBuf::from("/dev/shm"),
            source,
        })?;
        file.write_all(data).map_err(|source| PoshankaError::Io {
            path: std::path::PathBuf::from("/dev/shm"),
            source,
        })?;
        file.flush().map_err(|source| PoshankaError::Io {
            path: std::path::PathBuf::from("/dev/shm"),
            source,
        })?;

        let pool = shm.create_pool(file.as_fd(), size as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            width as i32,
            height as i32,
            stride,
            wl_shm::Format::Argb8888,
            qh,
            (),
        );
        // The buffer keeps the pool's memory; the pool itself is not needed.
        pool.destroy();

        self.surface.attach(Some(&buffer), 0, 0);
        self.surface
            .damage_buffer(0, 0, width as i32, height as i32);
        self.surface.commit();
        debug!(width, height, "stack painted");

        self.pool_file = Some(file);
        self.buffer = Some(buffer);
        Ok(())
    }

    fn destroy(self) {
        self.layer_surface.destroy();
        self.surface.destroy();
        // Destroying a buffer the compositor already released (and so
        // destroyed) again sends nothing.
        if let Some(buffer) = self.buffer {
            buffer.destroy();
        }
    }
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

impl Dispatch<wl_registry::WlRegistry, ()> for AppState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_compositor" => {
                    let compositor = registry.bind::<wl_compositor::WlCompositor, _, _>(
                        name,
                        5.min(version),
                        qh,
                        (),
                    );
                    state.compositor = Some(compositor);
                    state.try_sync_stack(qh);
                }
                "wl_shm" => {
                    let shm = registry.bind::<wl_shm::WlShm, _, _>(name, 1.min(version), qh, ());
                    state.shm = Some(shm);
                    state.try_sync_stack(qh);
                }
                "zwlr_layer_shell_v1" => {
                    let shell =
                        registry.bind::<ZwlrLayerShellV1, _, _>(name, 4.min(version), qh, ());
                    state.layer_shell = Some(shell);
                    state.try_sync_stack(qh);
                }
                "wl_seat" => {
                    let seat = registry.bind::<wl_seat::WlSeat, _, _>(name, 7.min(version), qh, ());
                    state.seat = Some(seat);
                }
                "wl_output" => {
                    let bound_version = 4.min(version);
                    if bound_version < 4 && !state.output_filter.is_empty() {
                        warn!(
                            name,
                            bound_version,
                            "compositor's wl_output does not support Name (needs v4); \
                             `[layer].output` filter cannot match this output"
                        );
                    }
                    let output =
                        registry.bind::<wl_output::WlOutput, _, _>(name, bound_version, qh, name);
                    state
                        .outputs
                        .insert(name, OutputEntry { output, name: None });
                    // No filter configured: this output is eligible immediately,
                    // without waiting for a `Name` event.
                    if state.output_filter.is_empty() {
                        state.dirty = true;
                    }
                    state.try_sync_stack(qh);
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } if state.outputs.remove(&name).is_some() => {
                if let Some(stack) = state.stack_surfaces.remove(&name) {
                    stack.destroy();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for AppState {
    fn event(
        state: &mut Self,
        _output: &wl_output::WlOutput,
        event: wl_output::Event,
        registry_name: &u32,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_output::Event::Name { name } = event else {
            return;
        };
        let Some(entry) = state.outputs.get_mut(registry_name) else {
            return;
        };
        entry.name = Some(name);
        state.dirty = true;
        state.try_sync_stack(qh);
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for AppState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities { capabilities } = event else {
            return;
        };
        let Ok(capabilities) = capabilities.into_result() else {
            return;
        };

        if capabilities.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
            state.pointer = Some(seat.get_pointer(qh, ()));
            debug!("pointer bound");
        }
        if capabilities.contains(wl_seat::Capability::Touch) && state.touch.is_none() {
            state.touch = Some(seat.get_touch(qh, ()));
            debug!("touch bound");
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for AppState {
    fn event(
        state: &mut Self,
        _pointer: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_pos = Some((surface_x, surface_y));
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_pos = Some((surface_x, surface_y));
            }
            wl_pointer::Event::Leave { .. } => {
                state.pointer_pos = None;
            }
            wl_pointer::Event::Button {
                button,
                state: button_state,
                ..
            } => {
                let Ok(button_state) = button_state.into_result() else {
                    return;
                };
                if button_state != wl_pointer::ButtonState::Released {
                    return;
                }
                if let Some(pos) = state.pointer_pos
                    && let Some(id) = state.card_at(pos)
                {
                    state.handle_pointer_click(id, button);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_touch::WlTouch, ()> for AppState {
    fn event(
        state: &mut Self,
        _touch: &wl_touch::WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_touch::Event::Down { x, y, .. } = event
            && let Some(id) = state.card_at((x, y))
        {
            state.handle_touch_down(id);
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, u32> for AppState {
    fn event(
        state: &mut Self,
        layer_surface: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        data: &u32,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let output_key = *data;
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => state.on_configure(output_key, layer_surface, serial, width, height, qh),
            zwlr_layer_surface_v1::Event::Closed => state.on_closed(output_key),
            _ => {}
        }
    }
}

impl Dispatch<wl_surface::WlSurface, u32> for AppState {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

wayland_client::delegate_noop!(AppState: ignore wl_compositor::WlCompositor);
wayland_client::delegate_noop!(AppState: ignore wl_shm::WlShm);
wayland_client::delegate_noop!(AppState: ignore wl_shm_pool::WlShmPool);

/// A released buffer is never painted into again (each paint makes a new
/// one), so it is destroyed; otherwise the compositor would keep its memory
/// for as long as poshanka runs.
impl Dispatch<wl_buffer::WlBuffer, ()> for AppState {
    fn event(
        _: &mut Self,
        buffer: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            buffer.destroy();
        }
    }
}
wayland_client::delegate_noop!(AppState: ignore ZwlrLayerShellV1);

#[cfg(test)]
mod tests;
