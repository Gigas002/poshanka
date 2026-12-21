use super::testing::{test_card, test_style};
use super::*;
use crate::FontContext;

#[test]
fn measure_card_fits_within_max_dimensions() {
    let style = test_style();
    let notification = test_card();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    assert_eq!(computed.width, style.width);
    assert!(computed.height <= style.height);
    assert!(computed.height > 0);
    assert_eq!(computed.blocks.len(), 2);
    assert!(computed.icon.is_some());
}

#[test]
fn measure_card_shrinks_for_short_content() {
    let mut style = test_style();
    style.height = 400;
    let mut notification = test_card();
    notification.body.clear();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    assert!(computed.height < style.height);
}
