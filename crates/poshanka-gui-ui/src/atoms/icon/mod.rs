//! A card's icon: where it comes from (a theme name, a file, or pixels sent with the
//! notification) and, with the `icons` feature, finding and decoding it.

#[cfg(feature = "icons")]
mod load;

#[cfg(feature = "icons")]
pub use load::{load_icon_pixmap, load_icon_pixmap_from_raw, resolve_icon_path};

/// Icon reference  (`icon.name` / `icon.path` /
/// raw pixel data).
///
/// `raw` (when present) is used directly; otherwise `path` is used directly;
/// otherwise `name` is looked up as an XDG icon-theme name under
/// [`CardStyle::icon_theme`](crate::CardStyle::icon_theme).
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
