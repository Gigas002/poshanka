//! poshanka's overlay on Wayland, on smithay-client-toolkit: a `zwlr_layer_shell_v1` surface
//! per output (or only the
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

pub use anchor::Corner;
pub use error::OverlayError;

use std::collections::HashMap;
use std::os::fd::BorrowedFd;

use rustix::event::{PollFd, PollFlags, poll};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::cursor_shape::CursorShapeManager;
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::touch::TouchHandler;
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use tracing::{debug, warn};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface, wl_touch};
use wayland_client::{Connection, EventQueue, Proxy, QueueHandle};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

/// The shared-memory pool's first size: a 400 × 600 stack at four bytes a pixel. It grows
/// when a paint needs more.
const INITIAL_POOL: usize = 400 * 600 * 4;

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
    /// Connects to the compositor named by the environment (`WAYLAND_DISPLAY`) and binds
    /// its globals; nothing is shown until [`Overlay::show`].
    ///
    /// # Errors
    ///
    /// [`OverlayError::Connect`] when there is no compositor to connect to,
    /// [`OverlayError::Missing`] when it lacks `wl_compositor`, `wl_shm` or the layer shell.
    pub fn connect(spec: OverlaySpec) -> Result<Self, OverlayError> {
        let conn = Connection::connect_to_env()?;
        let (globals, queue) = registry_queue_init::<State>(&conn)
            .map_err(|e| OverlayError::Protocol(format!("registry: {e}")))?;
        let state = State::bind(&globals, &queue.handle(), Placement::new(spec))?;
        Ok(Self { queue, state })
    }

    /// Shows `image` on every eligible output, now and on outputs that appear later.
    pub fn show(&mut self, image: Image) {
        self.state.content = Some(image);
        self.state.sync(&self.queue.handle());
    }

    /// Takes the overlay down from every output.
    pub fn hide(&mut self) {
        self.state.content = None;
        self.state.surfaces.clear();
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
        self.state.surfaces.clear();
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

/// Where the stack goes, from the [`OverlaySpec`].
#[derive(Debug, Clone, PartialEq)]
struct Placement {
    corner: Corner,
    base_margin: u32,
    layer: Layer,
    /// `[layer].output`: empty means every connected output; otherwise the `wl_output`
    /// name to match.
    output_filter: String,
}

impl Placement {
    fn new(spec: OverlaySpec) -> Self {
        Self {
            corner: spec.corner,
            base_margin: spec.margin,
            layer: parse_layer(&spec.layer),
            output_filter: spec.output,
        }
    }

    /// Whether the output named `name` should get a surface: every output when
    /// `[layer].output` is empty, otherwise only the one whose name matches it exactly.
    fn matches(&self, name: Option<&str>) -> bool {
        self.output_filter.is_empty() || name == Some(self.output_filter.as_str())
    }
}

/// A required global the compositor lacks.
fn missing<E: std::fmt::Display>(global: &'static str) -> impl FnOnce(E) -> OverlayError {
    move |e| OverlayError::Missing {
        global,
        reason: e.to_string(),
    }
}

struct State {
    placement: Placement,
    /// The image to show, if any.
    content: Option<Image>,
    /// Gestures not handed over yet.
    events: Vec<Event>,
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    /// One pool for every buffer: slots are reused once the compositor releases them.
    pool: SlotPool,
    cursor_shape: Option<CursorShapeManager>,
    seat: Option<wl_seat::WlSeat>,
    /// The pointer, and its cursor-shape device when the compositor has the protocol.
    pointer: Option<(wl_pointer::WlPointer, Option<WpCursorShapeDeviceV1>)>,
    touch: Option<wl_touch::WlTouch>,
    /// Last known pointer position, in the focused surface's local coordinates (cleared
    /// on `Leave`). Every output's surface shows the same image, so the position alone
    /// says where the gesture landed.
    pointer_pos: Option<(f64, f64)>,
    /// Live per-output surfaces, keyed by the output's `wl_registry` name.
    surfaces: HashMap<u32, StackSurface>,
}

/// One output's layer-shell surface and buffer state, holding the whole image.
struct StackSurface {
    output: wl_output::WlOutput,
    layer: LayerSurface,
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
    /// The buffer attached last, and its width: refilled for the next paint of the same
    /// size once the compositor has released it.
    buffer: Option<(Buffer, i32)>,
}

impl State {
    fn bind(
        globals: &wayland_client::globals::GlobalList,
        qh: &QueueHandle<Self>,
        placement: Placement,
    ) -> Result<Self, OverlayError> {
        let compositor = CompositorState::bind(globals, qh).map_err(missing("wl_compositor"))?;
        let layer_shell = LayerShell::bind(globals, qh).map_err(missing("zwlr_layer_shell_v1"))?;
        let shm = Shm::bind(globals, qh).map_err(missing("wl_shm"))?;
        let pool =
            SlotPool::new(INITIAL_POOL, &shm).map_err(|e| OverlayError::Shm(e.to_string()))?;
        // sctk announces only seats that come later through `new_seat`.
        let seats = SeatState::new(globals, qh);
        let seat = seats.seats().next();
        Ok(Self {
            placement,
            content: None,
            events: Vec::new(),
            registry: RegistryState::new(globals),
            outputs: OutputState::new(globals, qh),
            seats,
            compositor,
            layer_shell,
            shm,
            pool,
            cursor_shape: CursorShapeManager::bind(globals, qh).ok(),
            seat,
            pointer: None,
            touch: None,
            pointer_pos: None,
            surfaces: HashMap::new(),
        })
    }

    /// Puts the image on every eligible output, taking it off the others.
    fn sync(&mut self, qh: &QueueHandle<Self>) {
        let Some(image) = self.content.clone() else {
            return;
        };
        let eligible: Vec<(u32, wl_output::WlOutput)> = self
            .outputs
            .outputs()
            .filter_map(|output| {
                let info = self.outputs.info(&output)?;
                self.placement
                    .matches(info.name.as_deref())
                    .then_some((info.id, output))
            })
            .collect();
        self.surfaces
            .retain(|key, _| eligible.iter().any(|(k, _)| k == key));

        let margin = self.placement.corner.margins(self.placement.base_margin);
        for (key, output) in eligible {
            self.upsert_surface(qh, key, output, image.clone(), margin);
        }
    }

    fn upsert_surface(
        &mut self,
        qh: &QueueHandle<Self>,
        output_key: u32,
        output: wl_output::WlOutput,
        frame: Image,
        margin: (i32, i32, i32, i32),
    ) {
        if let Some(stack) = self.surfaces.get_mut(&output_key) {
            let size_changed = stack.requested_size != (frame.width, frame.height);
            let margin_changed = stack.margin != margin;

            if margin_changed {
                stack.margin = margin;
                let (top, right, bottom, left) = margin;
                stack.layer.set_margin(top, right, bottom, left);
            }

            if size_changed {
                stack.requested_size = (frame.width, frame.height);
                stack.unanswered.push(stack.requested_size);
                stack.configured = false;
                stack.layer.set_size(frame.width, frame.height);
                stack.pending_frame = Some(frame);
                stack.layer.commit();
            } else if stack.configured {
                if let Err(err) = stack.paint_frame(&mut self.pool, &frame) {
                    warn!(output_key, %err, "failed to repaint notification stack");
                }
            } else {
                stack.pending_frame = Some(frame);
                if margin_changed {
                    stack.layer.commit();
                }
            }
            return;
        }

        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            self.placement.layer,
            Some("poshanka"),
            Some(&output),
        );
        layer.set_anchor(self.placement.corner.anchor_bits());
        let (top, right, bottom, left) = margin;
        layer.set_margin(top, right, bottom, left);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(frame.width, frame.height);
        layer.commit();

        self.surfaces.insert(
            output_key,
            StackSurface {
                output,
                layer,
                requested_size: (frame.width, frame.height),
                unanswered: vec![(frame.width, frame.height)],
                configured: false,
                pending_frame: Some(frame),
                shown_frame: None,
                margin,
                buffer: None,
            },
        );
    }

    fn surface_key(&self, layer: &LayerSurface) -> Option<u32> {
        self.surfaces
            .iter()
            .find(|(_, s)| &s.layer == layer)
            .map(|(key, _)| *key)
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
    fn paint_frame(&mut self, pool: &mut SlotPool, frame: &Image) -> Result<(), OverlayError> {
        self.write_buffer(pool, frame.width, frame.height, frame.stride, &frame.data)?;
        self.shown_frame = Some(frame.clone());
        Ok(())
    }

    /// Fully transparent buffer, used only if the compositor configures a
    /// size that doesn't match the image (rare).
    fn paint_fallback(
        &mut self,
        pool: &mut SlotPool,
        width: u32,
        height: u32,
    ) -> Result<(), OverlayError> {
        let stride = width.saturating_mul(4) as i32;
        let size = (stride as u64).saturating_mul(u64::from(height));
        let data = vec![0u8; size as usize];
        self.write_buffer(pool, width, height, stride, &data)
    }

    /// Shows `data` in the buffer shown last when the compositor has released it and it is
    /// the same size, otherwise in a new one from `pool`.
    fn write_buffer(
        &mut self,
        pool: &mut SlotPool,
        width: u32,
        height: u32,
        stride: i32,
        data: &[u8],
    ) -> Result<(), OverlayError> {
        let (width, height) = (width as i32, height as i32);
        let shm = |e: &dyn std::fmt::Display| OverlayError::Shm(e.to_string());
        let buffer = match self.buffer.take() {
            Some((buffer, w))
                if w == width
                    && buffer.height() == height
                    && buffer.stride() == stride
                    && pool.canvas(&buffer).is_some() =>
            {
                buffer
            }
            _ => {
                pool.create_buffer(width, height, stride, wl_shm::Format::Argb8888)
                    .map_err(|e| shm(&e))?
                    .0
            }
        };
        let canvas = pool
            .canvas(&buffer)
            .ok_or_else(|| OverlayError::Shm("a new buffer is in use".into()))?;
        if canvas.len() != data.len() {
            return Err(OverlayError::Shm(format!(
                "an image of {} bytes for a {width}×{height} buffer of {} bytes",
                data.len(),
                canvas.len()
            )));
        }
        canvas.copy_from_slice(data);
        let surface = self.layer.wl_surface();
        buffer.attach_to(surface).map_err(|e| shm(&e))?;
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        debug!(width, height, "stack painted");
        self.buffer = Some((buffer, width));
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// sctk handlers
// ---------------------------------------------------------------------------

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if let Some(key) = self.surface_key(layer) {
            debug!(output_key = key, "layer surface closed by compositor");
            self.surfaces.remove(&key);
        }
        self.pointer_pos = None;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        // sctk has acknowledged it.
        let Some(output_key) = self.surface_key(layer) else {
            return;
        };
        let Some(stack) = self.surfaces.get_mut(&output_key) else {
            return;
        };
        let (width, height) = configure.new_size;
        let (width, height) = (width.max(1), height.max(1));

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
                stack.paint_frame(&mut self.pool, &frame)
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
                stack.paint_fallback(&mut self.pool, width, height)
            }
            None => stack.paint_fallback(&mut self.pool, width, height),
        };
        if let Err(err) = result {
            warn!(output_key, %err, "failed to paint notification stack");
        }
    }
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if !self.placement.output_filter.is_empty() && output.version() < 4 {
            warn!(
                version = output.version(),
                "compositor's wl_output has no name (needs v4); `[layer].output` cannot match it"
            );
        }
        self.sync(qh);
    }

    fn update_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: wl_output::WlOutput) {
        // Its name may have come only now.
        self.sync(qh);
    }

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.surfaces.retain(|_, s| s.output != output);
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        if self.seat.is_none() {
            self.seat = Some(seat);
        }
    }

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if self.seat.get_or_insert_with(|| seat.clone()) != &seat {
            return;
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            match self.seats.get_pointer(qh, &seat) {
                Ok(pointer) => {
                    let shape = self
                        .cursor_shape
                        .as_ref()
                        .map(|manager| manager.get_shape_device(&pointer, qh));
                    self.pointer = Some((pointer, shape));
                    debug!("pointer bound");
                }
                Err(e) => debug!(%e, "no pointer"),
            }
        }
        if capability == Capability::Touch && self.touch.is_none() {
            match self.seats.get_touch(qh, &seat) {
                Ok(touch) => {
                    self.touch = Some(touch);
                    debug!("touch bound");
                }
                Err(e) => debug!(%e, "no touch"),
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if self.seat.as_ref() != Some(&seat) {
            return;
        }
        if capability == Capability::Pointer
            && let Some((pointer, shape)) = self.pointer.take()
        {
            if let Some(shape) = shape {
                shape.destroy();
            }
            if pointer.version() >= 3 {
                pointer.release();
            }
        }
        if capability == Capability::Touch
            && let Some(touch) = self.touch.take()
            && touch.version() >= 3
        {
            touch.release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        if self.seat.as_ref() == Some(&seat) {
            self.seat = None;
        }
    }
}

impl PointerHandler for State {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            match event.kind {
                PointerEventKind::Enter { serial } => {
                    // The cursor is the client's to set on enter; without this it keeps
                    // whatever the surface it came from showed.
                    if let Some((_, Some(shape))) = &self.pointer {
                        shape.set_shape(serial, Shape::Default);
                    }
                    self.pointer_pos = Some(event.position);
                }
                PointerEventKind::Motion { .. } => self.pointer_pos = Some(event.position),
                PointerEventKind::Leave { .. } => self.pointer_pos = None,
                PointerEventKind::Release { button, .. } => {
                    let button = match button {
                        BTN_LEFT => Button::Left,
                        BTN_RIGHT => Button::Right,
                        BTN_MIDDLE => Button::Middle,
                        _ => continue,
                    };
                    if let Some((x, y)) = self.pointer_pos {
                        self.events.push(Event::Click { button, x, y });
                    }
                }
                PointerEventKind::Press { .. } | PointerEventKind::Axis { .. } => {}
            }
        }
    }
}

impl TouchHandler for State {
    fn down(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: u32,
        _: u32,
        _: wl_surface::WlSurface,
        _: i32,
        (x, y): (f64, f64),
    ) {
        self.events.push(Event::Touch { x, y });
    }

    fn up(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: u32,
        _: u32,
        _: i32,
    ) {
    }

    fn motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: u32,
        _: i32,
        _: (f64, f64),
    ) {
    }

    fn shape(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: i32,
        _: f64,
        _: f64,
    ) {
    }

    fn orientation(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: i32,
        _: f64,
    ) {
    }

    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch) {}
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(State);
delegate_dispatch2!(State);

#[cfg(test)]
mod tests;
