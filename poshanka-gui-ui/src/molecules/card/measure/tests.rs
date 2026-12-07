use crate::molecules::card::testing::{test_card, test_style};
use crate::{FontContext, measure_card};

#[test]
fn no_progress_rect_without_progress_value() {
    let style = test_style();
    let notification = test_card();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    assert!(computed.progress.is_none());
}

#[test]
fn no_progress_rect_when_height_is_zero() {
    let mut style = test_style();
    style.progress_height = 0;
    let mut notification = test_card();
    notification.progress = Some(50);
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    assert!(computed.progress.is_none());
}

#[test]
fn progress_rect_reserves_space_within_card_bounds() {
    let style = test_style();
    let mut notification = test_card();
    notification.progress = Some(40);
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");

    let progress = computed.progress.expect("progress rect");
    assert!((progress.fraction - 0.4).abs() < f64::EPSILON);
    assert!(
        progress.y + progress.height <= f64::from(computed.height),
        "progress bar (y={}, height={}) extends past card height {}",
        progress.y,
        progress.height,
        computed.height
    );
    // Bottom-aligned within the card's inner content area.
    let origin = f64::from(style.border_size + style.padding);
    assert!((progress.y + progress.height - (f64::from(computed.height) - origin)).abs() < 0.5);
}

#[test]
fn progress_value_out_of_range_clamps_to_full_range() {
    let style = test_style();
    let mut over = test_card();
    over.progress = Some(150);
    let mut under = test_card();
    under.progress = Some(-10);
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");

    let computed_over = measure_card(&style, &over, &font).expect("measure");
    assert!((computed_over.progress.unwrap().fraction - 1.0).abs() < f64::EPSILON);

    let computed_under = measure_card(&style, &under, &font).expect("measure");
    assert!((computed_under.progress.unwrap().fraction - 0.0).abs() < f64::EPSILON);
}

#[test]
fn icon_stays_within_card_bounds_when_shorter_than_icon() {
    // Reproduces the reported bug: a large icon (relative to a tall
    // configured max-height) combined with short text used to center the
    // icon against the *max* height instead of the actual shrink-to-fit
    // height, pushing it below the real card bounds.
    let mut style = test_style();
    style.height = 300;
    style.icon_size = 128;
    let mut notification = test_card();
    notification.body = "Short.".into();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");

    let icon = computed.icon.expect("icon rect");
    assert!(
        icon.y + icon.size <= f64::from(computed.height),
        "icon (y={}, size={}) extends past card height {}",
        icon.y,
        icon.size,
        computed.height
    );
    assert!(icon.y >= 0.0);
}

#[test]
fn text_stack_centers_vertically_when_icon_taller_than_text() {
    let mut style = test_style();
    style.height = 300;
    style.icon_size = 128;
    let mut notification = test_card();
    notification.body = "Short.".into();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");

    let origin = f64::from(style.border_size + style.padding);
    let first_block_y = computed.blocks[0].y;
    assert!(
        first_block_y > origin,
        "text block should be pushed down from the top edge to center within \
         the icon-driven card height, got y={first_block_y} (origin={origin})"
    );
}
