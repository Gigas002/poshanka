//! poshanka's library: notifications as a provider (notred) sends them, and the provider's
//! feed and commands. No config files, no drawing, no Wayland.

/// The provider: its feed script's lines, the first `list`, and the commands a click sends.
pub mod feed;
/// Notifications as the provider sends them, the stack's placement.
pub mod model;

pub use feed::{
    CommandError, FeedEvent, FeedMessage, FeedSignal, NotificationState, ParseFeedError,
    ProviderSpec, activate, close, fetch_list, input, parse_line, run_command, spawn_feed_exec,
};
pub use model::{IconRef, NotificationView, RawIconData, SubscriberSpec, Urgency};
