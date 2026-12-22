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
fn the_spec_places_the_stack_and_picks_its_outputs() {
    let placement = Placement::new(OverlaySpec {
        corner: Corner::BottomLeft,
        margin: 7,
        layer: "top".into(),
        output: "HDMI-A-1".into(),
    });
    assert_eq!(placement.corner, Corner::BottomLeft);
    assert_eq!(placement.base_margin, 7);
    assert_eq!(placement.layer, Layer::Top);
    assert!(placement.matches(Some("HDMI-A-1")));
    assert!(!placement.matches(Some("DP-1")));
    assert!(!placement.matches(None), "an output without a name yet");
    let every = Placement {
        output_filter: String::new(),
        ..placement
    };
    assert!(every.matches(None) && every.matches(Some("DP-1")));
}

/// Sway re-sends a surface's size when it first maps it. Arriving after a newer size was
/// asked for, that configure used to count as the answer: the newest frame was dropped for
/// a transparent one, and when the real answer came, nothing was left to paint, so the
/// stack stayed invisible (the live burst test failed 2 runs in 40 under load).
#[test]
fn a_configure_for_no_size_asked_for_waits_for_the_answer() {
    let mut unanswered = vec![(300, 290)];
    assert_eq!(classify(&mut unanswered, (300, 140)), Configure::Stale);
    assert_eq!(unanswered, [(300, 290)]);
    assert_eq!(classify(&mut unanswered, (300, 290)), Configure::Answer);
    assert!(unanswered.is_empty());
}

#[test]
fn a_configure_answers_its_size_and_the_older_ones() {
    let mut unanswered = vec![(300, 100), (300, 200), (300, 300)];
    assert_eq!(classify(&mut unanswered, (300, 200)), Configure::Older);
    assert_eq!(unanswered, [(300, 300)]);
    assert_eq!(classify(&mut unanswered, (300, 300)), Configure::Answer);
    // Nothing asked: an output change, say. It is painted.
    assert_eq!(classify(&mut unanswered, (300, 300)), Configure::Answer);
}
