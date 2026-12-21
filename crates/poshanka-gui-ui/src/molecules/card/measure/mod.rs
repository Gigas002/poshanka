//! Where each part of a card goes, and how big the card is.

use super::template::apply_template;
use super::{Card, CardStyle};
use crate::atoms::icon::IconRef;
use crate::atoms::text::FontContext;
use crate::error::RenderError;
use crate::tokens::IconPos;

const TEXT_GAP: f64 = 4.0;
const ICON_GAP: f64 = 4.0;
const PROGRESS_GAP: f64 = 4.0;

/// Where a card's icon goes.
#[derive(Debug, Clone, PartialEq)]
pub struct IconRect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Side.
    pub size: f64,
}

/// Where a card's progress bar goes.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressRect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Its full width.
    pub width: f64,
    /// Its thickness.
    pub height: f64,
    /// `0.0..=1.0` — `Card::progress` (`0..=100`) divided by 100.
    pub fraction: f64,
}

/// A block of text and where it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct TextBlock {
    /// Its markup, templates filled in.
    pub markup: String,
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// A card laid out: its size and where each part goes.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedCard {
    /// Width, in pixels.
    pub width: u32,
    /// Height, in pixels.
    pub height: u32,
    /// The text blocks, top to bottom.
    pub blocks: Vec<TextBlock>,
    /// Where the icon goes, if there is one.
    pub icon: Option<IconRect>,
    /// Icon metadata from the notification, carried through so `paint_computed`
    /// can resolve and rasterize the real icon (PNG/SVG) without needing the
    /// original `Card`.
    pub icon_ref: Option<IconRef>,
    /// The theme icon to use when the notification has none.
    pub fallback_icon_name: Option<String>,
    /// Where the progress bar goes, if any.
    pub progress: Option<ProgressRect>,
}

/// Lays out `notification` in `style`.
pub fn measure_card(
    style: &CardStyle,
    notification: &Card,
    font: &FontContext,
) -> Result<ComputedCard, RenderError> {
    let width = style.width.max(1);
    let max_height = style.height.max(1) as f64;
    let border = f64::from(style.border_size);
    let padding = f64::from(style.padding);
    let inner_w = f64::from(width) - 2.0 * (border + padding);
    let origin = border + padding;

    let progress_bar_h = f64::from(style.progress_height);
    let reserve_progress = notification.progress.is_some() && progress_bar_h > 0.0;
    let progress_reserved_h = if reserve_progress {
        PROGRESS_GAP + progress_bar_h
    } else {
        0.0
    };
    let max_inner_h = max_height - 2.0 * (border + padding) - progress_reserved_h;

    let icon_size = f64::from(style.icon_size.max(0));
    let reserve_icon = icon_size > 0.0;

    // Uses the theme's *maximum* height as a generous ceiling for text
    // wrapping only; icon placement and text centering are re-anchored below
    // once the card's actual (shrink-to-fit) height is known.
    let (text_x, text_y, text_w, text_h, mut icon) = text_region(
        style,
        inner_w,
        max_inner_h,
        icon_size,
        reserve_icon,
        origin,
        origin,
    );

    let mut blocks = Vec::new();
    let mut y = text_y;
    let mut used_h = 0.0;

    if let Some(tpl) = &style.app_template {
        let markup = apply_template(tpl, notification);
        let remaining = (text_h - used_h).max(0.0);
        let (_, block_h) = font.measure_markup(&markup, text_w, Some(remaining));
        blocks.push(TextBlock {
            markup,
            x: text_x,
            y,
            width: text_w,
            height: block_h,
        });
        used_h += block_h;
        y += block_h + TEXT_GAP;
    }

    let summary_markup = apply_template(&style.summary_template, notification);
    let summary_remaining = (text_h - used_h).max(0.0);
    let (_, summary_h) = font.measure_markup(&summary_markup, text_w, Some(summary_remaining));
    blocks.push(TextBlock {
        markup: summary_markup,
        x: text_x,
        y,
        width: text_w,
        height: summary_h,
    });
    used_h += summary_h;
    y += summary_h + TEXT_GAP;

    let body_markup = apply_template(&style.body_template, notification);
    let body_remaining = (text_h - used_h).max(0.0);
    let (_, body_h) = font.measure_markup(&body_markup, text_w, Some(body_remaining));
    blocks.push(TextBlock {
        markup: body_markup,
        x: text_x,
        y,
        width: text_w,
        height: body_h,
    });
    used_h += body_h;
    y += body_h;

    if let Some(tpl) = &style.id_template
        && !tpl.is_empty()
    {
        let markup = apply_template(tpl, notification);
        let remaining = (text_h - used_h).max(0.0);
        if remaining > 0.0 {
            y += TEXT_GAP;
            let (_, block_h) = font.measure_markup(&markup, text_w, Some(remaining));
            blocks.push(TextBlock {
                markup,
                x: text_x,
                y,
                width: text_w,
                height: block_h,
            });
            used_h += TEXT_GAP + block_h;
        }
    }

    let text_stack_h = used_h;
    let content_h = match style.icon_position {
        IconPos::Top | IconPos::Bottom if reserve_icon => icon_size + ICON_GAP + text_stack_h,
        _ if reserve_icon => text_stack_h.max(icon_size),
        _ => text_stack_h,
    };
    let content_h = content_h + progress_reserved_h;

    let natural_h = (2.0 * origin + content_h).round() as u32;
    let height = natural_h.min(style.height).max(1);
    let final_inner_h = (f64::from(height) - 2.0 * origin).max(0.0);
    // Available for text/icon content only — excludes the progress bar row
    // reserved at the bottom of the card.
    let content_avail_h = (final_inner_h - progress_reserved_h).max(0.0);

    // Text region's own vertical span: excludes icon + gap for Top/Bottom,
    // since those stack the icon and text along the same axis.
    let text_region_h = match style.icon_position {
        IconPos::Top | IconPos::Bottom if reserve_icon => {
            (content_avail_h - icon_size - ICON_GAP).max(0.0)
        }
        _ => content_avail_h,
    };

    // Vertically center the text stack within its region; horizontal
    // alignment is unaffected (still driven by `style.text_alignment`).
    let text_offset = ((text_region_h - text_stack_h) / 2.0).max(0.0);
    if text_offset > 0.0 {
        for block in &mut blocks {
            block.y += text_offset;
        }
    }

    // Re-anchor the icon to the card's actual height, not the theme's
    // configured maximum — `text_region` above only had the max height to
    // work with, which would otherwise center/place the icon far below the
    // real (shrink-to-fit) card bounds.
    if let Some(icon_rect) = icon.as_mut() {
        match style.icon_position {
            IconPos::Left | IconPos::Right => {
                icon_rect.y = origin + ((content_avail_h - icon_size) / 2.0).max(0.0);
            }
            IconPos::Bottom => {
                icon_rect.y = origin + text_region_h + ICON_GAP;
            }
            IconPos::Top => {}
        }
    }

    let progress = reserve_progress.then(|| ProgressRect {
        x: origin,
        y: origin + final_inner_h - progress_bar_h,
        width: inner_w,
        height: progress_bar_h,
        fraction: f64::from(notification.progress.unwrap_or(0).clamp(0, 100)) / 100.0,
    });

    Ok(ComputedCard {
        width,
        height,
        blocks,
        icon,
        icon_ref: notification.icon.clone(),
        fallback_icon_name: notification
            .desktop_entry
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| Some(notification.app_id.clone()).filter(|s| !s.is_empty())),
        progress,
    })
}

fn text_region(
    style: &CardStyle,
    inner_w: f64,
    inner_h: f64,
    icon_size: f64,
    reserve_icon: bool,
    origin_x: f64,
    origin_y: f64,
) -> (f64, f64, f64, f64, Option<IconRect>) {
    if !reserve_icon {
        return (origin_x, origin_y, inner_w.max(1.0), inner_h.max(1.0), None);
    }

    match style.icon_position {
        IconPos::Left => {
            let text_w = (inner_w - icon_size - ICON_GAP).max(1.0);
            let icon = IconRect {
                x: origin_x,
                y: origin_y + (inner_h - icon_size) / 2.0,
                size: icon_size,
            };
            (
                origin_x + icon_size + ICON_GAP,
                origin_y,
                text_w,
                inner_h,
                Some(icon),
            )
        }
        IconPos::Right => {
            let text_w = (inner_w - icon_size - ICON_GAP).max(1.0);
            let icon = IconRect {
                x: origin_x + text_w + ICON_GAP,
                y: origin_y + (inner_h - icon_size) / 2.0,
                size: icon_size,
            };
            (origin_x, origin_y, text_w, inner_h, Some(icon))
        }
        IconPos::Top => {
            let text_h = (inner_h - icon_size - ICON_GAP).max(1.0);
            let icon = IconRect {
                x: origin_x + (inner_w - icon_size) / 2.0,
                y: origin_y,
                size: icon_size,
            };
            (
                origin_x,
                origin_y + icon_size + ICON_GAP,
                inner_w,
                text_h,
                Some(icon),
            )
        }
        IconPos::Bottom => {
            let text_h = (inner_h - icon_size - ICON_GAP).max(1.0);
            let icon = IconRect {
                x: origin_x + (inner_w - icon_size) / 2.0,
                y: origin_y + text_h + ICON_GAP,
                size: icon_size,
            };
            (origin_x, origin_y, inner_w, text_h, Some(icon))
        }
    }
}

#[cfg(test)]
mod tests;
