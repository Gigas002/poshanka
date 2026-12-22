//! Draws the stack from its view model: each card painted (a card that fails is left out,
//! with a warning), bottom-anchored stacks reversed so the first card sits nearest the
//! edge, all composed into one image with each card's extent, at each scale asked for.

use poshanka_gui_ui::{CardRow, StackedFrame, compose_stack_at};
use poshanka_wayland::{Image, Scale, Scene};
use tracing::warn;

use super::view_model::StackVm;
use crate::widgets::card;

#[cfg(test)]
mod tests;

/// The composed stack: the scene and where each card landed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// What to show, at each scale.
    pub scene: Scene,
    /// Each card's extent in it, in logical pixels.
    pub rows: Vec<CardRow>,
}

/// The stack `vm` drawn at each of `scales` (1× when empty), or `None` when no card could
/// be (nothing to show).
pub fn draw(vm: &StackVm, scales: &[Scale]) -> Option<Drawn> {
    let scales = if scales.is_empty() {
        &[Scale::ONE][..]
    } else {
        scales
    };
    let factors: Vec<f64> = scales.iter().map(|s| s.factor()).collect();
    // Per scale, the cards painted at it.
    let mut rendered: Vec<Vec<StackedFrame>> = scales.iter().map(|_| Vec::new()).collect();
    for card in &vm.cards {
        match card::render(&card.style, &card.card, &factors) {
            Ok((size, frames)) => {
                for (at, frame) in rendered.iter_mut().zip(frames) {
                    at.push(StackedFrame {
                        id: card.id,
                        frame,
                        size,
                        margin: card.style.margin,
                    });
                }
            }
            Err(err) => {
                warn!(id = card.id, %err, "failed to render notification card; skipping");
            }
        }
    }
    if rendered.first().is_none_or(Vec::is_empty) {
        return None;
    }

    let mut images = Vec::with_capacity(scales.len());
    let mut layout = None;
    for (scale, mut frames) in scales.iter().zip(rendered) {
        // Bottom-anchored corners put the first (provider-order) card nearest the screen
        // edge: painted last (bottommost) in the composed image.
        if !vm.top {
            frames.reverse();
        }
        let composed = compose_stack_at(&frames, vm.gap, vm.right, scale.factor());
        images.push((
            *scale,
            Image {
                width: composed.frame.width,
                height: composed.frame.height,
                stride: composed.frame.stride,
                data: composed.frame.data,
            },
        ));
        layout.get_or_insert((composed.width, composed.height, composed.rows));
    }
    let (width, height, rows) = layout?;
    Some(Drawn {
        scene: Scene {
            width,
            height,
            images,
        },
        rows,
    })
}
