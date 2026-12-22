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
//!
//! HiDPI: the image comes as a [`Scene`], drawn at each [`Scale`] that
//! [`Overlay::scales`] asks for. A surface is drawn at the compositor's preferred scale
//! (`wp_fractional_scale_v1`, mapped back to the logical size with `wp_viewporter`) or,
//! without those, at its integer scale (`wl_surface.preferred_buffer_scale` or its
//! outputs', as a buffer scale). [`Overlay::rescaled`] says when a surface's scale
//! changed, and the scene should be drawn again.

mod anchor;
mod error;

pub use anchor::Corner;
pub use error::OverlayError;

use std::collections::HashMap;
use std::os::fd::BorrowedFd;
use std::sync::Arc;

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
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    wp_fractional_scale_v1::{self, WpFractionalScaleV1},
};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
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

/// A scale a surface is drawn at, as a numerator over 120 (`wp_fractional_scale_v1`'s
/// unit): 120 is 1×, 180 is 1.5×, 240 is 2×.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Scale(u32);

impl Scale {
    /// 1×: one buffer pixel per logical pixel.
    pub const ONE: Self = Self(120);

    /// The scale of `n`/120 (at least 1/120).
    pub fn from_numerator(n: u32) -> Self {
        Self(n.max(1))
    }

    /// The integer scale `n` (at least 1×).
    pub fn from_integer(n: i32) -> Self {
        Self(u32::try_from(n.max(1)).unwrap_or(1).saturating_mul(120))
    }

    /// The numerator over 120.
    pub fn numerator(self) -> u32 {
        self.0
    }

    /// The scale as a factor: 1.5 for 180.
    pub fn factor(self) -> f64 {
        f64::from(self.0) / 120.0
    }

    /// The whole number of times, when it is one (as a buffer scale must be).
    fn integer(self) -> Option<i32> {
        self.0
            .is_multiple_of(120)
            .then(|| i32::try_from(self.0 / 120).unwrap_or(1))
    }
}

/// The overlay's image, drawn at one or more scales: what [`Overlay::show`] takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    /// Logical width: the surface's size, whatever the scale.
    pub width: u32,
    /// Logical height.
    pub height: u32,
    /// The image at each scale, its pixels the logical size times the scale, rounded up.
    pub images: Vec<(Scale, Image)>,
}

impl Scene {
    /// The image to show at `want`: that scale's; failing that (a scene drawn before the
    /// scale changed), with a viewport the nearest larger one, else the largest; without
    /// one, an integer scale's (a buffer scale must be whole), the largest up to `want`.
    fn pick(&self, want: Scale, viewport: bool) -> Option<&(Scale, Image)> {
        if let Some(exact) = self.images.iter().find(|(s, _)| *s == want) {
            return Some(exact);
        }
        if viewport {
            self.images
                .iter()
                .filter(|(s, _)| *s > want)
                .min_by_key(|(s, _)| *s)
                .or_else(|| self.images.iter().max_by_key(|(s, _)| *s))
        } else {
            self.images
                .iter()
                .filter(|(s, _)| s.integer().is_some() && *s <= want)
                .max_by_key(|(s, _)| *s)
        }
    }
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

    /// Shows `scene` on every eligible output, now and on outputs that appear later, each
    /// surface at its scale.
    pub fn show(&mut self, scene: Scene) {
        self.state.content = Some(Arc::new(scene));
        self.state.sync(&self.queue.handle());
    }

    /// The scales the next scene should be drawn at: each eligible output's surface's, or
    /// for an output without a surface yet, its integer scale. 1× when there is none.
    pub fn scales(&self) -> Vec<Scale> {
        let mut scales: Vec<Scale> = self
            .state
            .eligible()
            .into_iter()
            .map(|(key, _, integer)| {
                self.state
                    .surfaces
                    .get(&key)
                    .map_or(Scale::from_integer(integer), StackSurface::scale)
            })
            .collect();
        scales.sort_unstable();
        scales.dedup();
        if scales.is_empty() {
            scales.push(Scale::ONE);
        }
        scales
    }

    /// Whether a surface's scale changed since the last call: the scene shown is not drawn
    /// at it, and should be again at [`Overlay::scales`].
    pub fn rescaled(&mut self) -> bool {
        std::mem::take(&mut self.state.rescaled)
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
    /// The scene to show, if any.
    content: Option<Arc<Scene>>,
    /// A surface's scale changed since [`Overlay::rescaled`] last said.
    rescaled: bool,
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
    viewporter: Option<WpViewporter>,
    fractional_scale: Option<WpFractionalScaleManagerV1>,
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
    /// Fractional scaling: the compositor's preferred scale for the surface, and a
    /// viewport that maps the buffer back to the logical size. Declared before `layer` so
    /// that they go before the surface does.
    fractional: Option<(WpFractionalScaleV1, WpViewport)>,
    /// `wp_fractional_scale_v1.preferred_scale`, once sent.
    preferred: Option<Scale>,
    /// The integer scale sctk tracks for the surface (`wl_surface.preferred_buffer_scale`,
    /// or the outputs it is on), used without fractional scaling.
    integer: i32,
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
    /// Scene to paint once the next configure is acked.
    pending_frame: Option<Arc<Scene>>,
    /// The scene last painted, repainted when the compositor configures the
    /// surface again without new content (sway sends a second configure
    /// right after a surface is first mapped).
    shown_frame: Option<Arc<Scene>>,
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
            rescaled: false,
            events: Vec::new(),
            registry: RegistryState::new(globals),
            outputs: OutputState::new(globals, qh),
            seats,
            compositor,
            layer_shell,
            shm,
            pool,
            viewporter: globals.bind(qh, 1..=1, ()).ok(),
            fractional_scale: globals.bind(qh, 1..=1, ()).ok(),
            cursor_shape: CursorShapeManager::bind(globals, qh).ok(),
            seat,
            pointer: None,
            touch: None,
            pointer_pos: None,
            surfaces: HashMap::new(),
        })
    }

    /// The outputs that get a surface: their registry names, the outputs, and their
    /// integer scales.
    fn eligible(&self) -> Vec<(u32, wl_output::WlOutput, i32)> {
        self.outputs
            .outputs()
            .filter_map(|output| {
                let info = self.outputs.info(&output)?;
                self.placement.matches(info.name.as_deref()).then_some((
                    info.id,
                    output,
                    info.scale_factor,
                ))
            })
            .collect()
    }

    /// Puts the scene on every eligible output, taking it off the others.
    fn sync(&mut self, qh: &QueueHandle<Self>) {
        let Some(scene) = self.content.clone() else {
            return;
        };
        let eligible = self.eligible();
        self.surfaces
            .retain(|key, _| eligible.iter().any(|(k, _, _)| k == key));

        let margin = self.placement.corner.margins(self.placement.base_margin);
        for (key, output, integer) in eligible {
            self.upsert_surface(qh, key, output, integer, Arc::clone(&scene), margin);
        }
    }

    fn upsert_surface(
        &mut self,
        qh: &QueueHandle<Self>,
        output_key: u32,
        output: wl_output::WlOutput,
        integer: i32,
        frame: Arc<Scene>,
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
                match stack.paint_frame(&mut self.pool, &frame) {
                    Ok(true) => {}
                    Ok(false) => self.rescaled = true,
                    Err(err) => warn!(output_key, %err, "failed to repaint notification stack"),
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
        let fractional = match (&self.viewporter, &self.fractional_scale) {
            (Some(viewporter), Some(manager)) => Some((
                manager.get_fractional_scale(&surface, qh, output_key),
                viewporter.get_viewport(&surface, qh, ()),
            )),
            _ => None,
        };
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
                fractional,
                preferred: None,
                integer: integer.max(1),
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

    fn surface_mut(&mut self, surface: &wl_surface::WlSurface) -> Option<&mut StackSurface> {
        self.surfaces
            .values_mut()
            .find(|s| s.layer.wl_surface() == surface)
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

impl Drop for StackSurface {
    fn drop(&mut self) {
        if let Some((fractional, viewport)) = self.fractional.take() {
            fractional.destroy();
            viewport.destroy();
        }
        // The layer surface (and its wl_surface) and the buffer go with their drop.
    }
}

impl StackSurface {
    /// The scale the surface is drawn at: the compositor's preferred fractional scale
    /// when it sent one, otherwise its integer scale.
    fn scale(&self) -> Scale {
        match (&self.fractional, self.preferred) {
            (Some(_), Some(scale)) => scale,
            _ => Scale::from_integer(self.integer),
        }
    }

    /// Tells the compositor how the next buffer, drawn at `scale`, maps to the logical
    /// `width` × `height`: through the viewport when there is one (any scale), otherwise
    /// as an integer buffer scale.
    fn set_scale(&self, scale: Scale, width: u32, height: u32) {
        let surface = self.layer.wl_surface();
        // wl_surface.set_buffer_scale came with version 3.
        let buffer_scale = |n: i32| {
            if surface.version() >= 3 {
                surface.set_buffer_scale(n);
            }
        };
        match &self.fractional {
            Some((_, viewport)) => {
                buffer_scale(1);
                viewport.set_destination(width as i32, height as i32);
            }
            None => buffer_scale(scale.integer().unwrap_or(1)),
        }
    }

    /// Paints the scene's image for the surface's scale. `Ok(false)` when it has none fit
    /// to show (a scene drawn before the scale changed, without a viewport): the scene has
    /// to be drawn again at [`Overlay::scales`].
    fn paint_frame(
        &mut self,
        pool: &mut SlotPool,
        frame: &Arc<Scene>,
    ) -> Result<bool, OverlayError> {
        let want = self.scale();
        let Some((scale, image)) = frame.pick(want, self.fractional.is_some()) else {
            debug!(
                want = want.numerator(),
                "no image at the surface's scale yet"
            );
            self.shown_frame = Some(Arc::clone(frame));
            return Ok(false);
        };
        self.set_scale(*scale, frame.width, frame.height);
        self.write_buffer(pool, image.width, image.height, image.stride, &image.data)?;
        self.shown_frame = Some(Arc::clone(frame));
        Ok(true)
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
        self.set_scale(Scale::ONE, width, height);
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
                match stack.paint_frame(&mut self.pool, &frame) {
                    Ok(painted) => {
                        self.rescaled |= !painted;
                        Ok(())
                    }
                    Err(err) => Err(err),
                }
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
        surface: &wl_surface::WlSurface,
        factor: i32,
    ) {
        let Some(stack) = self.surface_mut(surface) else {
            return;
        };
        let factor = factor.max(1);
        if stack.integer != factor {
            let before = stack.scale();
            stack.integer = factor;
            debug!(factor, "integer scale");
            if stack.scale() != before {
                self.rescaled = true;
            }
        }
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

// Fractional scaling and the viewporter, which sctk doesn't wrap: raw dispatch. Only
// `wp_fractional_scale_v1` has an event.

impl Dispatch<WpViewporter, ()> for State {
    fn event(
        _: &mut Self,
        _: &WpViewporter,
        _: <WpViewporter as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpViewport, ()> for State {
    fn event(
        _: &mut Self,
        _: &WpViewport,
        _: <WpViewport as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpFractionalScaleManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &WpFractionalScaleManagerV1,
        _: <WpFractionalScaleManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// The user data is the output key of the surface it scales.
impl Dispatch<WpFractionalScaleV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        output_key: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wp_fractional_scale_v1::Event::PreferredScale { scale } = event else {
            return;
        };
        let Some(stack) = state.surfaces.get_mut(output_key) else {
            return;
        };
        let scale = Scale::from_numerator(scale);
        if stack.preferred != Some(scale) {
            let before = stack.scale();
            stack.preferred = Some(scale);
            debug!(output_key, scale = scale.factor(), "preferred scale");
            if stack.scale() != before {
                state.rescaled = true;
            }
        }
    }
}

#[cfg(test)]
mod tests;
