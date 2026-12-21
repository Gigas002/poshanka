//! The cards to draw, built from the stack's state: each notification's style (from the
//! style source, overrides applied) and its content, in the provider's order.

use poshanka_core::{IconRef, NotificationView, RawIconData};
use poshanka_gui_ui::{Card, CardStyle};

use super::StackScreen;
use crate::ui::StyleSource;

#[cfg(test)]
mod tests;

/// The stack to draw.
#[derive(Debug, Clone)]
pub struct StackVm {
    /// The cards, in the provider's order.
    pub cards: Vec<CardVm>,
    /// Whether the stack grows down from the top (the first card on top).
    pub top: bool,
    /// Whether narrower cards hug the right edge.
    pub right: bool,
    /// Pixels between cards.
    pub gap: u32,
}

/// One card to draw.
#[derive(Debug, Clone)]
pub struct CardVm {
    /// The notification's id.
    pub id: u32,
    /// Its style.
    pub style: CardStyle,
    /// What it shows.
    pub card: Card,
}

/// The stack for `screen`, each card styled by `styles`.
pub fn build(screen: &StackScreen, styles: &mut dyn StyleSource) -> StackVm {
    StackVm {
        cards: screen
            .notifications()
            .iter()
            .map(|view| CardVm {
                id: view.id,
                style: styles.style_for(view),
                card: card(view),
            })
            .collect(),
        top: screen.corner.is_top(),
        right: screen.corner.is_right(),
        gap: screen.gap,
    }
}

/// What `notification`'s card shows.
pub fn card(notification: &NotificationView) -> Card {
    Card {
        id: notification.id,
        app_id: notification.app_id.clone(),
        summary: notification.summary.clone(),
        body: notification.body.clone(),
        body_markup: notification.body_markup,
        icon: notification.icon.as_ref().map(icon),
        progress: notification.progress,
        desktop_entry: notification.desktop_entry.clone(),
    }
}

fn icon(icon: &IconRef) -> poshanka_gui_ui::IconRef {
    poshanka_gui_ui::IconRef {
        name: icon.name.clone(),
        path: icon.path.clone(),
        raw: icon.raw.as_ref().map(raw),
    }
}

fn raw(raw: &RawIconData) -> poshanka_gui_ui::RawIconData {
    poshanka_gui_ui::RawIconData {
        width: raw.width,
        height: raw.height,
        rowstride: raw.rowstride,
        has_alpha: raw.has_alpha,
        bits_per_sample: raw.bits_per_sample,
        channels: raw.channels,
        data_base64: raw.data_base64.clone(),
    }
}
