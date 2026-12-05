use super::*;

#[test]
fn layers_by_name_and_overlay_otherwise() {
    assert_eq!(parse_layer("background"), Layer::Background);
    assert_eq!(parse_layer(" Bottom "), Layer::Bottom);
    assert_eq!(parse_layer("TOP"), Layer::Top);
    assert_eq!(parse_layer("overlay"), Layer::Overlay);
    assert_eq!(parse_layer("sideways"), Layer::Overlay);
}

#[test]
fn nothing_is_shown_until_an_image_is_given() {
    let state = State::new(OverlaySpec {
        corner: Corner::BottomLeft,
        margin: 7,
        layer: "top".into(),
        output: "HDMI-A-1".into(),
    });
    assert_eq!(state.corner, Corner::BottomLeft);
    assert_eq!(state.base_margin, 7);
    assert_eq!(state.layer, Layer::Top);
    assert_eq!(state.output_filter, "HDMI-A-1");
    assert!(state.content.is_none() && state.surfaces.is_empty() && state.events.is_empty());
    assert!(!state.globals_ready());
}
