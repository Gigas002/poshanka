//! poshanka's look: notification cards measured and painted into BGRA frames, and stacks
//! of them composed into one image, from plain values (a [`CardStyle`] and a [`Card`]).
//! Nothing here knows the provider or Wayland.
//!
//! - [`tokens`]: colors, and the style's choices (alignment, icon position, progress mode).
//! - [`atoms`]: text (fonts, markup, layout), icons, shapes.
//! - [`molecules`]: a card; a stack of cards.

pub mod atoms;
pub mod error;
pub mod molecules;
pub mod tokens;

pub use atoms::icon::{IconRef, RawIconData};
#[cfg(feature = "icons")]
pub use atoms::icon::{load_icon_pixmap, load_icon_pixmap_from_raw, resolve_icon_path};
pub use atoms::text::FontContext;
pub use error::RenderError;
pub use molecules::card::{
    Card, CardStyle, ComputedCard, Frame, IconRect, TextBlock, measure_card, paint_card,
    paint_computed, paint_computed_at, scaled_px,
};
pub use molecules::stack::{
    CardRow, ComposedStack, StackedFrame, compose_stack, compose_stack_at, stack_offsets,
};
pub use tokens::{
    IconPos, ParseHexRgbaError, ProgressMode, TextAlign, parse_hex_rgba, parse_hex_rgba_to_bgra,
    rgba_to_bgra,
};
