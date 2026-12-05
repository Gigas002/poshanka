use super::*;
use crate::screens::stack::view_model::CardVm;
use crate::testing::{notification, style};

fn vm(widths: &[u32], top: bool, right: bool) -> StackVm {
    StackVm {
        cards: widths
            .iter()
            .enumerate()
            .map(|(i, &width)| {
                let id = i as u32 + 1;
                CardVm {
                    id,
                    style: poshanka_gui_ui::CardStyle { width, ..style() },
                    card: view_model::card(&notification(id, "x")),
                }
            })
            .collect(),
        top,
        right,
        gap: 10,
    }
}

use crate::screens::stack::view_model;

#[test]
fn nothing_to_draw_is_none() {
    assert_eq!(draw(&vm(&[], true, true)), None);
}

#[test]
fn a_top_stack_starts_with_the_first_card() {
    let drawn = draw(&vm(&[300, 300], true, true)).unwrap();
    assert_eq!(drawn.rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(drawn.rows[0].y_start, 0);
    assert_eq!(drawn.rows[1].y_start, drawn.rows[0].y_end + 10);
    assert_eq!(drawn.image.width, 300);
    assert_eq!(drawn.image.height, drawn.rows[1].y_end);
    assert_eq!(
        drawn.image.data.len(),
        drawn.image.stride as usize * drawn.image.height as usize
    );
}

#[test]
fn a_bottom_stack_ends_with_the_first_card() {
    let drawn = draw(&vm(&[300, 300], false, false)).unwrap();
    assert_eq!(drawn.rows.iter().map(|r| r.id).collect::<Vec<_>>(), [2, 1]);
}

#[test]
fn narrower_cards_hug_the_anchored_side() {
    let right = draw(&vm(&[300, 200], true, true)).unwrap();
    assert_eq!((right.rows[1].x_start, right.rows[1].x_end), (100, 300));
    let left = draw(&vm(&[300, 200], true, false)).unwrap();
    assert_eq!((left.rows[1].x_start, left.rows[1].x_end), (0, 200));
}

#[test]
fn a_card_that_cannot_be_drawn_is_left_out() {
    // Wider than the renderer can paint.
    let drawn = draw(&vm(&[300, 70_000], true, true)).unwrap();
    assert_eq!(drawn.rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1]);
    assert_eq!(draw(&vm(&[70_000], true, true)), None);
}
