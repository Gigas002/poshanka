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

fn image(scale: Scale) -> (Scale, Image) {
    let side = (10.0 * scale.factor()).ceil() as u32;
    (
        scale,
        Image {
            width: side,
            height: side,
            stride: (side * 4) as i32,
            data: vec![0; (side * side * 4) as usize],
        },
    )
}

fn scene(scales: &[Scale]) -> Scene {
    Scene {
        width: 10,
        height: 10,
        images: scales.iter().map(|&s| image(s)).collect(),
    }
}

#[test]
fn scales_are_numerators_over_120_and_integer_only_when_whole() {
    assert_eq!(Scale::from_integer(2), Scale::from_numerator(240));
    assert_eq!(Scale::from_integer(0), Scale::ONE);
    assert_eq!(Scale::from_numerator(0), Scale::from_numerator(1));
    assert_eq!(Scale::from_numerator(180).factor(), 1.5);
    assert_eq!(Scale::from_numerator(240).integer(), Some(2));
    assert_eq!(Scale::from_numerator(180).integer(), None);
    assert!(Scale::from_numerator(150) < Scale::from_integer(2));
}

#[test]
fn a_surface_shows_its_own_scale_s_image() {
    let s = scene(&[
        Scale::ONE,
        Scale::from_numerator(180),
        Scale::from_integer(2),
    ]);
    for want in [
        Scale::ONE,
        Scale::from_numerator(180),
        Scale::from_integer(2),
    ] {
        assert_eq!(s.pick(want, true).unwrap().0, want);
        assert_eq!(s.pick(want, false).unwrap().0, want);
    }
}

#[test]
fn with_a_viewport_a_missing_scale_takes_the_next_larger_image_else_the_largest() {
    let s = scene(&[Scale::ONE, Scale::from_integer(2)]);
    assert_eq!(
        s.pick(Scale::from_numerator(150), true).unwrap().0,
        Scale::from_integer(2)
    );
    assert_eq!(
        s.pick(Scale::from_integer(3), true).unwrap().0,
        Scale::from_integer(2)
    );
}

#[test]
fn without_a_viewport_only_an_integer_scale_up_to_the_wanted_one_will_do() {
    let s = scene(&[Scale::ONE, Scale::from_numerator(180)]);
    assert_eq!(s.pick(Scale::from_integer(2), false).unwrap().0, Scale::ONE);
    let fractional_only = scene(&[Scale::from_numerator(180)]);
    assert!(
        fractional_only
            .pick(Scale::from_integer(2), false)
            .is_none()
    );
    assert!(fractional_only.pick(Scale::ONE, false).is_none());
}
