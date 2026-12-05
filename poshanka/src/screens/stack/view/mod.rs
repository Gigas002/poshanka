//! Draws the stack from its view model: each card painted (a card that fails is left out,
//! with a warning), bottom-anchored stacks reversed so the first card sits nearest the
//! edge, all composed into one image with each card's extent.

use poshanka_gui_ui::{CardRow, StackedFrame, compose_stack};
use poshanka_wayland::Image;
use tracing::warn;

use super::view_model::StackVm;
use crate::widgets::card;

#[cfg(test)]
mod tests;

/// The composed stack: the image and where each card landed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// What to show.
    pub image: Image,
    /// Each card's extent in it.
    pub rows: Vec<CardRow>,
}

/// The stack `vm` drawn, or `None` when no card could be (nothing to show).
pub fn draw(vm: &StackVm) -> Option<Drawn> {
    let mut rendered: Vec<StackedFrame> = Vec::with_capacity(vm.cards.len());
    for card in &vm.cards {
        match card::render(&card.style, &card.card) {
            Ok(frame) => rendered.push(StackedFrame {
                id: card.id,
                frame,
                margin: card.style.margin,
            }),
            Err(err) => {
                warn!(id = card.id, %err, "failed to render notification card; skipping");
            }
        }
    }
    if rendered.is_empty() {
        return None;
    }

    // Bottom-anchored corners put the first (provider-order) card nearest the screen
    // edge: painted last (bottommost) in the composed image.
    if !vm.top {
        rendered.reverse();
    }

    let (composed, rows) = compose_stack(&rendered, vm.gap, vm.right);
    Some(Drawn {
        image: Image {
            width: composed.width,
            height: composed.height,
            stride: composed.stride,
            data: composed.data,
        },
        rows,
    })
}
