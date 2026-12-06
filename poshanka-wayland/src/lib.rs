//! poshanka's overlay on Wayland: a `zwlr_layer_shell_v1` surface per output (or only the
//! named one), showing one image, the whole stack of cards, anchored to a corner; pointer
//! clicks and touches on it as plain [`Event`]s with their position. It knows nothing of
//! notifications or of how the image was drawn.
//!
//! [`Overlay::show`] keeps the image and puts it on every eligible output, now and as
//! outputs appear; [`Overlay::hide`] takes the surfaces down. [`Overlay::wait`] sends what
//! is queued, waits for the compositor or one of the caller's descriptors, and reads what
//! arrived; [`Overlay::events`] hands over the gestures since.

mod anchor;
mod error;

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::os::fd::{AsFd, BorrowedFd};

use rustix::event::{PollFd, PollFlags, poll};
use tracing::{debug, warn};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_surface, wl_touch,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

pub use anchor::Corner;
pub use error::OverlayError;

/// Linux input event codes for pointer buttons (`linux/input-event-codes.h`).
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

/// An image to show: premultiplied ARGB8888, **BGRA** in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Pixels across.
    pub width: u32,
    /// Pixels down.
    pub height: u32,
    /// Bytes per row.
    pub stride: i32,
    /// The pixels.
    pub data: Vec<u8>,
}

/// Where the overlay goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlaySpec {
    /// The corner it is anchored to.
    pub corner: Corner,
    /// Pixels from the screen's side edge.
    pub margin: u32,
    /// The layer: `background`, `bottom`, `top`, or anything else for `overlay`.
    pub layer: String,
    /// The output's name, or empty for every output.
    pub output: String,
}

/// A pointer button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// The primary button.
    Left,
    /// The secondary button.
    Right,
    /// The middle button.
    Middle,
}

/// A gesture on the overlay, at a position in the shown image's pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// A button was released over the overlay.
    Click {
        /// Which.
        button: Button,
        /// Where, across.
        x: f64,
        /// Where, down.
        y: f64,
    },
    /// A finger touched the overlay.
    Touch {
        /// Where, across.
        x: f64,
        /// Where, down.
        y: f64,
    },
}

/// The overlay: the connection, its event queue, and the surfaces.
pub struct Overlay {
    queue: EventQueue<State>,
    state: State,
}

impl Overlay {
    /// Connects to the compositor named by the environment (`WAYLAND_DISPLAY`) and asks
    /// for its globals; nothing is shown until [`Overlay::show`].
    ///
    /// # Errors
    ///
    /// [`OverlayError::Connect`] when there is no compositor to connect to.
    pub fn connect(spec: OverlaySpec) -> Result<Self, OverlayError> {
        let conn = Connection::connect_to_env()?;
        let queue = conn.new_event_queue();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        Ok(Self {
            queue,
            state: State::new(spec),
        })
    }

    /// Shows `image` on every eligible output, now or once the compositor is ready, and on
    /// outputs that appear later.
    pub fn show(&mut self, image: Image) {
        self.state.content = Some(image);
        self.state.sync(&self.queue.handle());
    }

    /// Takes the overlay down from every output.
    pub fn hide(&mut self) {
        self.state.content = None;
        self.state.destroy_surfaces();
    }

    /// The gestures since the last call.
    pub fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.state.events)
    }

    /// Sends what is queued, waits until the compositor or one of `others` has something
    /// to read (a signal interrupting the wait is not an error), reads the compositor's
    /// events, and says which of `others` are readable.
    ///
    /// # Errors
    ///
    /// [`OverlayError::Protocol`] when the connection fails or the compositor sends an
    /// error.
    pub fn wait(&mut self, others: &[BorrowedFd<'_>]) -> Result<Vec<bool>, OverlayError> {
        let protocol = |what: &str, e: &dyn std::fmt::Display| {
            OverlayError::Protocol(format!("{what} failed: {e}"))
        };
        let read_guard = loop {
            self.queue.flush().map_err(|e| protocol("flush", &e))?;
            self.queue
                .dispatch_pending(&mut self.state)
                .map_err(|e| protocol("dispatch", &e))?;
            if let Some(guard) = self.queue.prepare_read() {
                break guard;
            }
        };

        let mut pollfds = vec![PollFd::from_borrowed_fd(
            read_guard.connection_fd(),
            PollFlags::IN,
        )];
        pollfds.extend(
            others
                .iter()
                .map(|fd| PollFd::from_borrowed_fd(*fd, PollFlags::IN)),
        );
        loop {
            match poll(&mut pollfds, None) {
                // A signal arrived (its handler may have made a descriptor readable).
                Ok(0) | Err(rustix::io::Errno::INTR) => continue,
                Ok(_) => break,
                Err(e) => return Err(protocol("poll", &e)),
            }
        }
        let readable = pollfds[1..]
            .iter()
            .map(|fd| !fd.revents().is_empty())
            .collect();
        drop(pollfds);

        // `poll` may have woken us for another descriptor alone, with nothing to read on
        // the Wayland socket; `read` reports that as `WouldBlock`, not a protocol failure,
        // since the read was only prepared speculatively.
        match read_guard.read() {
            Ok(_) => {}
            Err(wayland_client::backend::WaylandError::Io(e))
                if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(protocol("read", &e)),
        }
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| protocol("dispatch", &e))?;
        Ok(readable)
    }

    /// Takes the surfaces down and sends that, as far as the connection still allows.
    pub fn close(mut self) {
        self.state.destroy_surfaces();
        // Best effort: the connection may be what ended the loop.
        let _ = self.queue.flush();
    }
}

fn parse_layer(layer: &str) -> Layer {
    match layer.trim().to_ascii_lowercase().as_str() {
        "background" => Layer::Background,
        "bottom" => Layer::Bottom,
        "top" => Layer::Top,
        _ => Layer::Overlay,
    }
}

struct State {
    corner: Corner,
    base_margin: u32,
    layer: Layer,
    /// The image to show, if any.
    content: Option<Image>,
    /// Gestures not handed over yet.
    events: Vec<Event>,
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<ZwlrLayerShellV1>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    touch: Option<wl_touch::WlTouch>,
    /// Last known pointer position, in the focused surface's local coordinates (cleared
    /// on `Leave`). Every output's surface shows the same image, so the position alone
    /// says where the gesture landed.
    pointer_pos: Option<(f64, f64)>,
    /// `[layer].output`: empty means every connected output; otherwise the `wl_output`
    /// name to match (see [`OutputEntry`]).
    output_filter: String,
    /// Known `wl_output` globals, keyed by `wl_registry` name.
    outputs: HashMap<u32, OutputEntry>,
    /// Live per-output surfaces, keyed by `wl_registry` output name.
    surfaces: HashMap<u32, StackSurface>,
}

/// A bound `wl_output` global and its name (from the `wl_output::Event::Name`
/// event, `wl_output` version ≥ 4), used to match `[layer].output`.
struct OutputEntry {
    output: wl_output::WlOutput,
    name: Option<String>,
}

/// One output's layer-shell surface and SHM buffer state, holding the whole image.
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
    /// Image to paint once the next configure is acked.
    pending_frame: Option<Image>,
    /// The image last painted, repainted when the compositor configures the
    /// surface again without new content (sway sends a second configure
    /// right after a surface is first mapped).
    shown_frame: Option<Image>,
    margin: (i32, i32, i32, i32),
    /// Backing file of the attached buffer, kept until the next paint.
    pool_file: Option<File>,
    /// The attached buffer; destroyed when the compositor releases it (see
    /// the `wl_buffer` dispatch) or with the surface.
    buffer: Option<wl_buffer::WlBuffer>,
}

impl State {
    fn new(spec: OverlaySpec) -> Self {
        Self {
            corner: spec.corner,
            base_margin: spec.margin,
            layer: parse_layer(&spec.layer),
            content: None,
            events: Vec::new(),
            compositor: None,
            shm: None,
            layer_shell: None,
            seat: None,
            pointer: None,
            touch: None,
            pointer_pos: None,
            output_filter: spec.output,
            outputs: HashMap::new(),
            surfaces: HashMap::new(),
        }
    }

    fn globals_ready(&self) -> bool {
        self.compositor.is_some() && self.shm.is_some() && self.layer_shell.is_some()
    }

    /// Whether `entry` should get a surface: every output when `[layer].output` is empty,
    /// otherwise only the output whose `wl_output::Event::Name` matches it exactly.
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

    fn destroy_surfaces(&mut self) {
        for (_, surface) in self.surfaces.drain() {
            surface.destroy();
        }
    }

    /// Puts the image on every eligible output (taking it off the others), once the
    /// compositor's globals are bound.
    fn sync(&mut self, qh: &QueueHandle<Self>) {
        if !self.globals_ready() {
            return;
        }
        let Some(image) = self.content.clone() else {
            return;
        };
        let output_keys = self.eligible_output_keys();
        let keep_keys: HashSet<u32> = output_keys.iter().copied().collect();

        let stale: Vec<u32> = self
            .surfaces
            .keys()
            .copied()
            .filter(|key| !keep_keys.contains(key))
            .collect();
        for key in stale {
            if let Some(surface) = self.surfaces.remove(&key) {
                surface.destroy();
            }
        }

        let margin = self.corner.margins(self.base_margin);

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
                image.clone(),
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
        frame: Image,
        margin: (i32, i32, i32, i32),
        compositor: &wl_compositor::WlCompositor,
        layer_shell: &ZwlrLayerShellV1,
        shm: &wl_shm::WlShm,
    ) {
        if let Some(stack) = self.surfaces.get_mut(&output_key) {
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

        self.surfaces.insert(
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
        let Some(stack) = self.surfaces.get_mut(&output_key) else {
            return;
        };

        let width = width.max(1);
        let height = height.max(1);

        match classify(&mut stack.unanswered, (width, height)) {
            Configure::Older => {
                debug!(
                    output_key,
                    width, height, "configure for an older size; waiting"
                );
                return;
            }
            Configure::Stale => {
                debug!(
                    output_key,
                    width, height, "configure for no size asked for; waiting"
                );
                return;
            }
            Configure::Answer => {}
        }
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
        if let Some(stack) = self.surfaces.remove(&output_key) {
            stack.destroy();
        }
        self.pointer_pos = None;
    }
}

/// What a configure of `size` is, given the sizes asked for with `set_size` and not
/// answered yet, oldest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Configure {
    /// The answer to the newest size asked for, or a configure with nothing asked: paint.
    Answer,
    /// The answer to an older size, while a newer one is still unanswered: keep the newest
    /// frame for its answer instead of painting it at the wrong size.
    Older,
    /// A size not asked for while one is unanswered: the compositor re-sending the size the
    /// surface has (sway does when it first maps). The answer is still coming.
    Stale,
}

/// Classifies a configure of `size` and drops the sizes it answers from `unanswered`.
/// A configure answers the latest `set_size` the compositor saw, and the ones before it.
fn classify(unanswered: &mut Vec<(u32, u32)>, size: (u32, u32)) -> Configure {
    match unanswered.iter().position(|&s| s == size) {
        Some(pos) => {
            unanswered.drain(..=pos);
            if unanswered.is_empty() {
                Configure::Answer
            } else {
                Configure::Older
            }
        }
        None if unanswered.is_empty() => Configure::Answer,
        None => Configure::Stale,
    }
}

impl StackSurface {
    fn paint_frame(
        &mut self,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<State>,
        frame: &Image,
    ) -> Result<(), OverlayError> {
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
    /// size that doesn't match the image (rare).
    fn paint_fallback(
        &mut self,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<State>,
        width: u32,
        height: u32,
    ) -> Result<(), OverlayError> {
        let stride = width.saturating_mul(4) as i32;
        let size = (stride as u64).saturating_mul(u64::from(height));
        let data = vec![0u8; size as usize];
        self.write_buffer(shm, qh, width, height, stride, &data)
    }

    fn write_buffer(
        &mut self,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<State>,
        width: u32,
        height: u32,
        stride: i32,
        data: &[u8],
    ) -> Result<(), OverlayError> {
        let size = (stride as u64).saturating_mul(u64::from(height));

        // The previous buffer is destroyed when the compositor releases it.
        self.buffer.take();
        self.pool_file.take();

        let shm_error = |source| OverlayError::Io {
            path: std::path::PathBuf::from("/dev/shm"),
            source,
        };
        let mut file = tempfile::tempfile_in("/dev/shm").map_err(shm_error)?;
        file.write_all(data).map_err(shm_error)?;
        file.flush().map_err(shm_error)?;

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

impl Dispatch<wl_registry::WlRegistry, ()> for State {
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
                    state.sync(qh);
                }
                "wl_shm" => {
                    let shm = registry.bind::<wl_shm::WlShm, _, _>(name, 1.min(version), qh, ());
                    state.shm = Some(shm);
                    state.sync(qh);
                }
                "zwlr_layer_shell_v1" => {
                    let shell =
                        registry.bind::<ZwlrLayerShellV1, _, _>(name, 4.min(version), qh, ());
                    state.layer_shell = Some(shell);
                    state.sync(qh);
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
                        state.sync(qh);
                    }
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } if state.outputs.remove(&name).is_some() => {
                if let Some(stack) = state.surfaces.remove(&name) {
                    stack.destroy();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for State {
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
        state.sync(qh);
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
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

impl Dispatch<wl_pointer::WlPointer, ()> for State {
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
            }
            | wl_pointer::Event::Motion {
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
                let button = match button {
                    BTN_LEFT => Button::Left,
                    BTN_RIGHT => Button::Right,
                    BTN_MIDDLE => Button::Middle,
                    _ => return,
                };
                if let Some((x, y)) = state.pointer_pos {
                    state.events.push(Event::Click { button, x, y });
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_touch::WlTouch, ()> for State {
    fn event(
        state: &mut Self,
        _touch: &wl_touch::WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_touch::Event::Down { x, y, .. } = event {
            state.events.push(Event::Touch { x, y });
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, u32> for State {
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

impl Dispatch<wl_surface::WlSurface, u32> for State {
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

wayland_client::delegate_noop!(State: ignore wl_compositor::WlCompositor);
wayland_client::delegate_noop!(State: ignore wl_shm::WlShm);
wayland_client::delegate_noop!(State: ignore wl_shm_pool::WlShmPool);

/// A released buffer is never painted into again (each paint makes a new
/// one), so it is destroyed; otherwise the compositor would keep its memory
/// for as long as poshanka runs.
impl Dispatch<wl_buffer::WlBuffer, ()> for State {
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
wayland_client::delegate_noop!(State: ignore ZwlrLayerShellV1);

#[cfg(test)]
mod tests;
