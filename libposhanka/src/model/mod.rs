// ── Runtime spec types ────────────────────────────────────────────────────────

/// Subscriber-wide configuration: placement, layer shell, and provider feed wiring.
#[derive(Debug, Clone)]
pub struct SubscriberSpec {
    // [stack]
    /// `[stack].gap`: pixels between cards.
    pub stack_gap: u32,
    // [placement]
    /// `[placement].anchor`: the corner (`top-right`, …).
    pub anchor: String,
    /// `[placement].margin`: pixels from the screen's edges.
    pub margin: u32,
    // [layer]
    /// `[layer].layer`: `background`, `bottom`, `top` or `overlay`.
    pub layer: String,
    /// `[layer].output`: the output's name, or empty for every output.
    pub output: String,
    // [provider]
    /// `[provider].exec`: the feed script.
    pub exec: Option<String>,
    /// `[provider].command`: the one-shot CLI.
    pub command: Option<String>,
    /// `[provider].socket`: passed to it as `--socket`.
    pub socket: Option<String>,
}

/// One notification from a provider feed `list` / subscribe `update` payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationView {
    /// The provider's id.
    pub id: u32,
    /// The sending app.
    pub app_id: String,
    /// The title.
    pub summary: String,
    /// The text.
    pub body: String,
    /// How urgent.
    pub urgency: Urgency,
    /// Freedesktop `expire_timeout` semantics: `-1` = server default, `0` = never
    /// expire, `>0` = milliseconds. `None` when the provider omits the field.
    pub timeout_ms: Option<i32>,
    /// Whether it offers actions (a left click activates instead of closing).
    pub has_actions: bool,
    /// Its icon, if any.
    pub icon: Option<IconRef>,
    /// FDN `value` hint (progress percent, `0..=100`); `None` when the
    /// provider omits it or reported it out of range.
    pub progress: Option<i32>,
    /// FDN `category` hint (e.g. `"email.arrived"`).
    pub category: Option<String>,
    /// FDN `desktop-entry` hint (desktop file id, no `.desktop` suffix).
    pub desktop_entry: Option<String>,
    /// Whether `body` may contain Pango markup the sender expects rendered
    /// (provider's `body_markup` capability snapshot) rather than escaped
    /// plain text.
    pub body_markup: bool,
}

/// Icon reference from a provider feed payload (`icon.name` / `icon.path` /
/// raw pixel data).
///
/// `raw` (when present) is used directly; otherwise `path` is used directly;
/// otherwise `name` is looked up as an XDG icon-theme name under
/// `CardStyle::icon_theme`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IconRef {
    /// An icon-theme name.
    pub name: Option<String>,
    /// A file.
    pub path: Option<String>,
    /// Pixels sent with the notification.
    pub raw: Option<RawIconData>,
}

/// Raw pixel buffer from the FDN `image-data` hint (notred wire `IconRef::Raw`)
/// — used by senders (chat app avatars, etc.) with no icon-theme name or
/// on-disk file. `data_base64` is decoded lazily at render time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawIconData {
    /// Pixels across.
    pub width: i32,
    /// Pixels down.
    pub height: i32,
    /// Bytes per row, including any padding (may exceed `width * channels`).
    pub rowstride: i32,
    /// Whether a fourth channel is alpha.
    pub has_alpha: bool,
    /// Bits per channel (8).
    pub bits_per_sample: i32,
    /// Channels per pixel (3 or 4).
    pub channels: i32,
    /// The pixels, base64.
    pub data_base64: String,
}

/// How urgent a notification is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    /// Low.
    Low,
    /// Normal.
    Normal,
    /// Critical.
    Critical,
}
