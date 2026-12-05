//! poshanka's library: notifications as a provider (notred) sends them, the provider's feed
//! and commands, and, until they move to their own crates, the card renderer and the Wayland
//! overlay (docs/PLAN.md).

/// Hex colors (`#RRGGBB[AA]`) to the BGRA bytes buffers use.
pub mod color;
/// What can go wrong at run time.
pub mod error;
/// The provider: its feed script's lines, the first `list`, and the commands a click sends.
pub mod feed;
#[cfg(feature = "icons")]
pub mod icon;
/// Notifications as the provider sends them, a card's style, the stack's placement.
pub mod model;
/// Cards measured and painted into BGRA frames.
pub mod render;
/// Starting the stack: the first `list`, the feed thread, the overlay.
pub mod subscriber;
pub mod wayland;

pub use color::{ParseHexRgbaError, parse_hex_rgba, parse_hex_rgba_to_bgra, rgba_to_bgra};
pub use error::PoshankaError;
pub use feed::{
    CommandError, FeedEvent, FeedMessage, FeedSignal, NotificationState, ParseFeedError,
    ProviderSpec, activate, close, fetch_list, input, parse_line, run_command, spawn_feed_exec,
};
#[cfg(feature = "icons")]
pub use icon::{load_icon_pixmap, load_icon_pixmap_from_raw, resolve_icon_path};
pub use model::{
    CardStyle, IconPos, IconRef, NotificationView, ProgressMode, RawIconData, SubscriberSpec,
    TextAlign, Urgency,
};
pub use render::{ComputedCard, FontContext, Frame, measure_card, paint_card};
pub use subscriber::{SubscriberRun, run as run_subscriber};
pub use wayland::{FeedHandle, StyleSource, run_overlay};
