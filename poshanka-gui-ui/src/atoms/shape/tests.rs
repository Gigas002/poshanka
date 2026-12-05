use vello_cpu::kurbo::Shape;

use super::rounded_rect;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn the_radius_is_clamped_to_half_the_shorter_side() {
    for r in [0.0, 8.0, 20.0, 500.0] {
        let b = rounded_rect(10.0, 20.0, 100.0, 40.0, r).bounding_box();
        assert!(
            close(b.x0, 10.0) && close(b.y0, 20.0) && close(b.x1, 110.0) && close(b.y1, 60.0),
            "radius {r}: {b:?}"
        );
    }
    // Clamped to 20: a pill, the same as asking for 20, smaller than the rectangle.
    let clamped = rounded_rect(0.0, 0.0, 100.0, 40.0, 500.0).area();
    let pill = rounded_rect(0.0, 0.0, 100.0, 40.0, 20.0).area();
    assert!(close(clamped, pill), "{clamped} vs {pill}");
    assert!(pill.abs() < 4000.0);
    assert!(close(
        rounded_rect(0.0, 0.0, 100.0, 40.0, 0.0).area().abs(),
        4000.0
    ));
}
