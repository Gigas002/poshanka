//! A card: a notification's content painted in its style, with the style's font.

use poshanka_gui_ui::{
    Card, CardStyle, FontContext, Frame, RenderError, measure_card, paint_computed_at,
};

#[cfg(test)]
mod tests;

/// `card` painted in `style` at each of `scales`: its logical size, and a frame per scale,
/// in their order. Laid out once.
///
/// # Errors
///
/// When the font cannot be set up or the card is too large to paint at a scale.
pub fn render(
    style: &CardStyle,
    card: &Card,
    scales: &[f64],
) -> Result<((u32, u32), Vec<Frame>), RenderError> {
    let font = FontContext::new(&style.font_name, style.font_size)?;
    let computed = measure_card(style, card, &font)?;
    let frames = scales
        .iter()
        .map(|&scale| paint_computed_at(style, &computed, &font, scale))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(((computed.width, computed.height.max(1)), frames))
}
