use super::FontContext;
use crate::TextAlign;

#[test]
fn long_text_is_ellipsized_to_max_height() {
    let font = FontContext::new("sans-serif", 14.0).expect("font");
    let text = "word ".repeat(200);
    let (_, one_line) = font.measure_markup("x", 200.0, None);
    let (_, full) = font.measure_markup(&text, 200.0, None);
    assert!(
        full > one_line * 3.0,
        "unbounded text should wrap to many lines"
    );

    let max_h = one_line * 2.5;
    let (_, clipped) = font.measure_markup(&text, 200.0, Some(max_h));
    assert!(clipped <= max_h, "clipped height {clipped} exceeds {max_h}");
    assert!(
        clipped >= one_line * 1.5,
        "two whole lines should still fit"
    );

    let layout = font.layout_markup(&text, 200.0, Some(max_h), &TextAlign::Left);
    assert_eq!(layout.len(), 2, "only the lines that fit are kept");
}

#[test]
fn ellipsized_text_keeps_at_least_one_line() {
    let font = FontContext::new("sans-serif", 14.0).expect("font");
    let (_, one_line) = font.measure_markup("x", 200.0, None);
    let (_, clipped) = font.measure_markup(&"word ".repeat(50), 200.0, Some(1.0));
    assert!((clipped - one_line).abs() < 0.5);
}
