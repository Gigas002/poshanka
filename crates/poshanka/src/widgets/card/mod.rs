//! A card: a notification's content painted in its style, with the style's font.

use poshanka_gui_ui::{Card, CardStyle, FontContext, Frame, RenderError, paint_card};

#[cfg(test)]
mod tests;

/// `card` painted in `style`.
///
/// # Errors
///
/// When the font cannot be set up or the card is too large to paint.
pub fn render(style: &CardStyle, card: &Card) -> Result<Frame, RenderError> {
    let font = FontContext::new(&style.font_name, style.font_size)?;
    paint_card(style, card, &font)
}
