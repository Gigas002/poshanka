use super::anchor::Corner;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Anchor;

// ── Corner::parse ──────────────────────────────────────────────────────────────

#[test]
fn parses_all_known_corners() {
    assert_eq!(Corner::parse("top-left"), Corner::TopLeft);
    assert_eq!(Corner::parse("top-right"), Corner::TopRight);
    assert_eq!(Corner::parse("bottom-left"), Corner::BottomLeft);
    assert_eq!(Corner::parse("bottom-right"), Corner::BottomRight);
}

#[test]
fn parse_is_case_and_whitespace_insensitive() {
    assert_eq!(Corner::parse("  Bottom-Left "), Corner::BottomLeft);
    assert_eq!(Corner::parse("BOTTOM-RIGHT"), Corner::BottomRight);
}

#[test]
fn unknown_anchor_falls_back_to_top_right() {
    assert_eq!(Corner::parse("center"), Corner::TopRight);
    assert_eq!(Corner::parse(""), Corner::TopRight);
}

// ── Corner::anchor_bits ────────────────────────────────────────────────────────

#[test]
fn anchor_bits_match_corner() {
    assert_eq!(Corner::TopLeft.anchor_bits(), Anchor::Top | Anchor::Left);
    assert_eq!(Corner::TopRight.anchor_bits(), Anchor::Top | Anchor::Right);
    assert_eq!(
        Corner::BottomLeft.anchor_bits(),
        Anchor::Bottom | Anchor::Left
    );
    assert_eq!(
        Corner::BottomRight.anchor_bits(),
        Anchor::Bottom | Anchor::Right
    );
}

// ── Corner::margins ─────────────────────────────────────────────────────────────

#[test]
fn top_left_margin_grows_top_keeps_left_fixed() {
    let (top, right, bottom, left) = Corner::TopLeft.margins(16, 40);
    assert_eq!((top, right, bottom, left), (40, 0, 0, 16));
}

#[test]
fn top_right_margin_grows_top_keeps_right_fixed() {
    let (top, right, bottom, left) = Corner::TopRight.margins(16, 40);
    assert_eq!((top, right, bottom, left), (40, 16, 0, 0));
}

#[test]
fn bottom_left_margin_grows_bottom_keeps_left_fixed() {
    let (top, right, bottom, left) = Corner::BottomLeft.margins(16, 40);
    assert_eq!((top, right, bottom, left), (0, 0, 40, 16));
}

#[test]
fn bottom_right_margin_grows_bottom_keeps_right_fixed() {
    let (top, right, bottom, left) = Corner::BottomRight.margins(16, 40);
    assert_eq!((top, right, bottom, left), (0, 16, 40, 0));
}

// ── Corner::is_top / is_right ───────────────────────────────────────────────────

#[test]
fn is_top_true_only_for_top_corners() {
    assert!(Corner::TopLeft.is_top());
    assert!(Corner::TopRight.is_top());
    assert!(!Corner::BottomLeft.is_top());
    assert!(!Corner::BottomRight.is_top());
}

#[test]
fn is_right_true_only_for_right_corners() {
    assert!(Corner::TopRight.is_right());
    assert!(Corner::BottomRight.is_right());
    assert!(!Corner::TopLeft.is_right());
    assert!(!Corner::BottomLeft.is_right());
}
