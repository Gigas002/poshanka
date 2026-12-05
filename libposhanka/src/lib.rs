//! poshanka's library: notifications as a provider (notred) sends them, the provider's feed
//! and commands, and, until it moves to its own crates, the Wayland overlay (docs/PLAN.md).
//! Cards are drawn by `poshanka-gui-ui`.

/// What can go wrong at run time.
pub mod error;
/// The provider: its feed script's lines, the first `list`, and the commands a click sends.
pub mod feed;
/// Notifications as the provider sends them, the stack's placement.
pub mod model;
/// Starting the stack: the first `list`, the feed thread, the overlay.
pub mod subscriber;
pub mod wayland;

pub use error::PoshankaError;
pub use feed::{
    CommandError, FeedEvent, FeedMessage, FeedSignal, NotificationState, ParseFeedError,
    ProviderSpec, activate, close, fetch_list, input, parse_line, run_command, spawn_feed_exec,
};
pub use model::{IconRef, NotificationView, RawIconData, SubscriberSpec, Urgency};
pub use subscriber::{SubscriberRun, run as run_subscriber};
pub use wayland::{FeedHandle, StyleSource, run_overlay};
