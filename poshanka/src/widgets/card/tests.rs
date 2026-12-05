use poshanka_gui_ui::CardStyle;

use super::*;
use crate::screens::stack::view_model::card;
use crate::testing::{notification, style};

#[test]
fn a_card_is_its_style_s_width_and_fits_its_height() {
    let frame = render(&style(), &card(&notification(1, "hello"))).unwrap();
    assert_eq!(frame.width, 300);
    assert!(frame.height > 0 && frame.height <= 40);
    assert_eq!(frame.stride, 300 * 4);
    // The background (BGRA 0x60, 0x40, 0x20) inside the border.
    let at = |x: usize, y: usize| &frame.data[y * frame.stride as usize + x * 4..][..4];
    assert_eq!(at(150, 3), [0x60, 0x40, 0x20, 0xff]);
}

#[test]
fn a_card_too_wide_to_paint_is_an_error() {
    let style = CardStyle {
        width: 70_000,
        ..style()
    };
    let err = render(&style, &card(&notification(1, "x"))).unwrap_err();
    assert!(err.to_string().contains("exceeds renderer limits"), "{err}");
}
