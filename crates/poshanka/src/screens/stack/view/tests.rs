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
    assert_eq!(draw(&vm(&[], true, true), &[]), None);
}

#[test]
fn a_top_stack_starts_with_the_first_card() {
    let drawn = draw(&vm(&[300, 300], true, true), &[]).unwrap();
    assert_eq!(drawn.rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(drawn.rows[0].y_start, 0);
    assert_eq!(drawn.rows[1].y_start, drawn.rows[0].y_end + 10);
    assert_eq!(drawn.scene.width, 300);
    assert_eq!(drawn.scene.height, drawn.rows[1].y_end);
    let [(scale, image)] = &drawn.scene.images[..] else {
        panic!("one image at 1x");
    };
    assert_eq!(*scale, Scale::ONE);
    assert_eq!((image.width, image.height), (300, drawn.scene.height));
    assert_eq!(
        image.data.len(),
        image.stride as usize * image.height as usize
    );
}

#[test]
fn a_bottom_stack_ends_with_the_first_card() {
    let drawn = draw(&vm(&[300, 300], false, false), &[]).unwrap();
    assert_eq!(drawn.rows.iter().map(|r| r.id).collect::<Vec<_>>(), [2, 1]);
}

#[test]
fn narrower_cards_hug_the_anchored_side() {
    let right = draw(&vm(&[300, 200], true, true), &[]).unwrap();
    assert_eq!((right.rows[1].x_start, right.rows[1].x_end), (100, 300));
    let left = draw(&vm(&[300, 200], true, false), &[]).unwrap();
    assert_eq!((left.rows[1].x_start, left.rows[1].x_end), (0, 200));
}

#[test]
fn a_card_that_cannot_be_drawn_is_left_out() {
    // Wider than the renderer can paint.
    let drawn = draw(&vm(&[300, 70_000], true, true), &[]).unwrap();
    assert_eq!(drawn.rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1]);
    assert_eq!(draw(&vm(&[70_000], true, true), &[]), None);
}

#[test]
fn each_scale_gets_its_image_and_the_rows_stay_logical() {
    let one = draw(&vm(&[300, 200], true, true), &[]).unwrap();
    let scales = [
        Scale::ONE,
        Scale::from_numerator(180),
        Scale::from_integer(2),
    ];
    let drawn = draw(&vm(&[300, 200], true, true), &scales).unwrap();
    assert_eq!(drawn.rows, one.rows);
    assert_eq!(
        (drawn.scene.width, drawn.scene.height),
        (one.scene.width, one.scene.height)
    );
    let sizes: Vec<(Scale, u32, u32)> = drawn
        .scene
        .images
        .iter()
        .map(|(s, i)| (*s, i.width, i.height))
        .collect();
    let h = drawn.scene.height;
    assert_eq!(
        sizes,
        [
            (Scale::ONE, 300, h),
            (scales[1], 450, (f64::from(h) * 1.5).ceil() as u32),
            (scales[2], 600, h * 2),
        ]
    );
    // The 1x image is the one drawn without scales.
    assert_eq!(drawn.scene.images[0], one.scene.images[0]);
}
