//! A card: its style and content, measured ([`measure_card`]) and painted
//! ([`paint_card`]) into a [`Frame`].

mod measure;
mod paint;
mod template;

pub use measure::{ComputedCard, IconRect, ProgressRect, TextBlock, measure_card};
pub use paint::{Frame, paint_card, paint_computed, paint_computed_at, scaled_px};

use crate::atoms::icon::IconRef;
use crate::tokens::{IconPos, ProgressMode, TextAlign};

/// Resolved visual style for a notification card.
///
/// Colors are stored as validated BGRA bytes. poshanka applies the theme's
/// overrides per notification before drawing it.
#[derive(Debug, Clone)]
pub struct CardStyle {
    // colors
    /// The card's fill.
    pub background_bgra: [u8; 4],
    /// The text.
    pub foreground_bgra: [u8; 4],
    /// The border.
    pub border_bgra: [u8; 4],
    /// The progress bar.
    pub progress_bgra: [u8; 4],
    // font
    /// The font family.
    pub font_name: String,
    /// The font size, in points.
    pub font_size: f64,
    // layout
    /// The card's width, in pixels.
    pub width: u32,
    /// Its largest height; shorter content makes it shorter.
    pub height: u32,
    /// Space inside the border.
    pub padding: u32,
    /// Transparent space around the card, outside its click area.
    pub margin: u32,
    // border
    /// The border's width; `0` for none.
    pub border_size: u32,
    /// The corners' radius.
    pub border_radius: u32,
    // text
    /// How lines sit.
    pub text_alignment: TextAlign,
    /// Markup for the summary; `{summary}`, `{body}`, `{app_id}`, `{id}` are filled in.
    pub summary_template: String,
    /// Markup for the body, filled in the same way.
    pub body_template: String,
    /// Markup for an app line, if any.
    pub app_template: Option<String>,
    /// Markup for an id line, if any.
    pub id_template: Option<String>,
    // icons
    /// The icon's side, in pixels; `0` for none.
    pub icon_size: i32,
    /// Where the icon sits.
    pub icon_position: IconPos,
    /// The XDG icon theme names are looked up in.
    pub icon_theme: String,
    /// The icon for notifications without one; empty for none.
    pub icon_default_name: String,
    /// How the progress bar is drawn.
    pub progress_mode: ProgressMode,
    /// Bar thickness in pixels; `0` disables the bar even when a notification
    /// carries a `progress` value.
    pub progress_height: u32,
}

/// What a card shows: a notification's text, its icon and its progress.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Card {
    /// Filled into the templates as `{id}`.
    pub id: u32,
    /// The sending app (`{app_id}`); also the icon looked up when there is none.
    pub app_id: String,
    /// The title (`{summary}`).
    pub summary: String,
    /// The text (`{body}`).
    pub body: String,
    /// Whether `body` is markup to render rather than text to escape.
    pub body_markup: bool,
    /// The icon, if any.
    pub icon: Option<IconRef>,
    /// Percent done, `0..=100`, if the card shows progress.
    pub progress: Option<i32>,
    /// A desktop entry whose icon to use when there is none.
    pub desktop_entry: Option<String>,
}

#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
