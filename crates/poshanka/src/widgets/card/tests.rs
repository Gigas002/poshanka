use poshanka_gui_ui::CardStyle;

use super::*;
use crate::screens::stack::view_model::card;
use crate::testing::{notification, style};

#[test]
fn a_card_is_its_style_s_width_and_fits_its_height() {
    let (size, frames) = render(&style(), &card(&notification(1, "hello")), &[1.0]).unwrap();
    let frame = &frames[0];
    assert_eq!((frame.width, frame.height), size);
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
    let err = render(&style, &card(&notification(1, "x")), &[1.0]).unwrap_err();
    assert!(err.to_string().contains("exceeds renderer limits"), "{err}");
}

#[test]
fn a_card_is_laid_out_once_and_painted_at_each_scale() {
    let (size, frames) = render(&style(), &card(&notification(1, "hello")), &[1.0, 2.0]).unwrap();
    assert_eq!(size.0, 300);
    let sizes: Vec<(u32, u32)> = frames.iter().map(|f| (f.width, f.height)).collect();
    assert_eq!(sizes, [size, (size.0 * 2, size.1 * 2)]);
}
