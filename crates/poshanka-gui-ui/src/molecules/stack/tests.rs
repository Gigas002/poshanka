use super::*;

fn solid_frame(id: u32, width: u32, height: u32, fill: u8) -> StackedFrame {
    let stride = (width * 4) as i32;
    let data = vec![fill; (stride as u64 * height as u64) as usize];
    StackedFrame {
        id,
        frame: Frame {
            width,
            height,
            stride,
            data,
        },
        size: (width, height),
        margin: 0,
    }
}

/// A card of `width` × `height` logical pixels painted at `scale`, filled with `fill`.
fn scaled_frame(id: u32, width: u32, height: u32, scale: f64, fill: u8) -> StackedFrame {
    let (pw, ph) = (scaled_px(width, scale), scaled_px(height, scale));
    StackedFrame {
        size: (width, height),
        ..solid_frame(id, pw, ph, fill)
    }
}

// ── stack_offsets ────────────────────────────────────────────────────────────

#[test]
fn empty_heights_yields_no_offsets() {
    assert!(stack_offsets(&[], 10, 0).is_empty());
}

#[test]
fn first_card_sits_at_base_margin() {
    let offsets = stack_offsets(&[50], 10, 16);
    assert_eq!(offsets, vec![16]);
}

#[test]
fn cards_stack_with_gap_between_them() {
    let offsets = stack_offsets(&[50, 30, 80], 10, 16);
    // card 0: 16
    // card 1: 16 + 50 + 10 = 76
    // card 2: 76 + 30 + 10 = 116
    assert_eq!(offsets, vec![16, 76, 116]);
}

#[test]
fn zero_gap_and_margin_packs_cards_back_to_back() {
    let offsets = stack_offsets(&[20, 20, 20], 0, 0);
    assert_eq!(offsets, vec![0, 20, 40]);
}

#[test]
fn saturates_instead_of_overflowing() {
    let offsets = stack_offsets(&[u32::MAX, 10], u32::MAX, u32::MAX);
    assert_eq!(offsets[0], u32::MAX);
    assert_eq!(offsets[1], u32::MAX);
}

// ── compose_stack ────────────────────────────────────────────────────────────

#[test]
fn compose_stack_empty_input_yields_1x1_and_no_rows() {
    let (frame, rows) = compose_stack(&[], 10, false);
    assert_eq!((frame.width, frame.height), (1, 1));
    assert!(rows.is_empty());
}

#[test]
fn compose_stack_single_frame_matches_its_own_size() {
    let frames = vec![solid_frame(1, 100, 40, 0xAA)];
    let (frame, rows) = compose_stack(&frames, 10, false);
    assert_eq!((frame.width, frame.height), (100, 40));
    assert_eq!(
        rows,
        vec![CardRow {
            id: 1,
            x_start: 0,
            x_end: 100,
            y_start: 0,
            y_end: 40,
        }]
    );
}

#[test]
fn compose_stack_stacks_vertically_with_gap() {
    let frames = vec![solid_frame(1, 100, 40, 0xAA), solid_frame(2, 100, 30, 0xBB)];
    let (frame, rows) = compose_stack(&frames, 10, false);
    // height = 40 + gap(10) + 30
    assert_eq!(frame.height, 80);
    assert_eq!(rows[0].y_start, 0);
    assert_eq!(rows[0].y_end, 40);
    assert_eq!(rows[1].y_start, 50);
    assert_eq!(rows[1].y_end, 80);
}

#[test]
fn compose_stack_width_is_the_widest_card() {
    let frames = vec![solid_frame(1, 100, 20, 0xAA), solid_frame(2, 60, 20, 0xBB)];
    let (frame, _) = compose_stack(&frames, 0, false);
    assert_eq!(frame.width, 100);
}

#[test]
fn compose_stack_left_aligns_narrower_cards_by_default() {
    let frames = vec![solid_frame(1, 100, 20, 0xAA), solid_frame(2, 60, 20, 0xBB)];
    let (_, rows) = compose_stack(&frames, 0, false);
    assert_eq!(rows[1].x_start, 0);
    assert_eq!(rows[1].x_end, 60);
}

#[test]
fn compose_stack_right_aligns_narrower_cards_when_requested() {
    let frames = vec![solid_frame(1, 100, 20, 0xAA), solid_frame(2, 60, 20, 0xBB)];
    let (_, rows) = compose_stack(&frames, 0, true);
    assert_eq!(rows[1].x_start, 40);
    assert_eq!(rows[1].x_end, 100);
}

#[test]
fn compose_stack_copies_pixel_data_into_correct_position() {
    let frames = vec![solid_frame(1, 10, 5, 0x11), solid_frame(2, 10, 5, 0x22)];
    let (frame, rows) = compose_stack(&frames, 0, false);

    // Sample a pixel from card 1's region (top) and card 2's region (bottom).
    let px_at = |x: u32, y: u32| -> u8 {
        let off = y as usize * frame.stride as usize + x as usize * 4;
        frame.data[off]
    };
    assert_eq!(px_at(0, rows[0].y_start), 0x11);
    assert_eq!(px_at(0, rows[1].y_start), 0x22);
}

#[test]
fn compose_stack_leaves_gap_transparent() {
    let frames = vec![solid_frame(1, 10, 5, 0xFF), solid_frame(2, 10, 5, 0xFF)];
    let (frame, rows) = compose_stack(&frames, 6, false);
    // A row strictly inside the gap between the two cards should stay zeroed
    // (fully transparent), not bleed either card's fill color.
    let gap_y = rows[0].y_end + 2;
    assert!(gap_y < rows[1].y_start);
    let off = gap_y as usize * frame.stride as usize;
    assert_eq!(frame.data[off], 0);
}

// ── [layout].margin ──────────────────────────────────────────────────────────

fn with_margin(mut frame: StackedFrame, margin: u32) -> StackedFrame {
    frame.margin = margin;
    frame
}

#[test]
fn compose_stack_surrounds_each_card_with_its_margin() {
    let frames = vec![
        with_margin(solid_frame(1, 100, 40, 0xAA), 5),
        with_margin(solid_frame(2, 100, 30, 0xBB), 5),
    ];
    let (frame, rows) = compose_stack(&frames, 10, false);
    // 5 + 40 + 5 | gap 10 | 5 + 30 + 5
    assert_eq!((frame.width, frame.height), (110, 100));
    assert_eq!(
        rows,
        vec![
            CardRow {
                id: 1,
                x_start: 5,
                x_end: 105,
                y_start: 5,
                y_end: 45
            },
            CardRow {
                id: 2,
                x_start: 5,
                x_end: 105,
                y_start: 65,
                y_end: 95
            },
        ]
    );
    // The margin is transparent and not part of the card.
    assert_eq!(frame.data[0], 0);
}

#[test]
fn compose_stack_margins_are_per_card() {
    // An override gave the second card more room; right-anchored, it sits
    // further from the screen's side edge than the first.
    let frames = vec![
        with_margin(solid_frame(1, 100, 20, 0xAA), 0),
        with_margin(solid_frame(2, 100, 20, 0xBB), 20),
    ];
    let (frame, rows) = compose_stack(&frames, 0, true);
    assert_eq!(frame.width, 140);
    assert_eq!((rows[0].x_start, rows[0].x_end), (40, 140));
    assert_eq!((rows[1].x_start, rows[1].x_end), (20, 120));
    assert_eq!((rows[1].y_start, rows[1].y_end), (40, 60));
}

// ── scale ────────────────────────────────────────────────────────────────────

#[test]
fn at_scale_two_the_buffer_doubles_and_the_rows_stay_logical() {
    let frames = [
        scaled_frame(1, 100, 40, 2.0, 0xAA),
        scaled_frame(2, 60, 20, 2.0, 0xBB),
    ];
    let one = compose_stack_at(
        &[solid_frame(1, 100, 40, 0xAA), solid_frame(2, 60, 20, 0xBB)],
        10,
        true,
        1.0,
    );
    let two = compose_stack_at(&frames, 10, true, 2.0);
    assert_eq!((two.width, two.height), (one.width, one.height));
    assert_eq!((two.width, two.height), (100, 70));
    assert_eq!((two.frame.width, two.frame.height), (200, 140));
    assert_eq!(two.rows, one.rows);

    // The second card, right-aligned, starts at logical (40, 50): pixel (80, 100).
    let px = |x: usize, y: usize| two.frame.data[y * two.frame.stride as usize + x * 4];
    assert_eq!(px(80, 100), 0xBB);
    assert_eq!(px(79, 100), 0, "left of the narrower card");
    assert_eq!(px(80, 99), 0, "the gap");
    assert_eq!(px(199, 139), 0xBB);
}

#[test]
fn at_a_fractional_scale_cards_round_to_whole_pixels_inside_the_buffer() {
    let frames = [
        scaled_frame(1, 101, 41, 1.5, 0xAA),
        scaled_frame(2, 101, 41, 1.5, 0xBB),
    ];
    let c = compose_stack_at(&frames, 5, false, 1.5);
    assert_eq!((c.width, c.height), (101, 87));
    assert_eq!((c.frame.width, c.frame.height), (152, 131));
    assert_eq!(c.frame.data.len(), 152 * 131 * 4);
    // The second card's top row: logical 46, pixel 69.
    let px = |x: usize, y: usize| c.frame.data[y * c.frame.stride as usize + x * 4];
    assert_eq!(px(0, 69), 0xBB);
    assert_eq!(px(151, 130), 0xBB, "clipped to the buffer, not past it");
}

#[test]
fn compose_stack_is_compose_stack_at_one() {
    let frames = [solid_frame(1, 30, 10, 1), solid_frame(2, 20, 10, 2)];
    let (frame, rows) = compose_stack(&frames, 3, true);
    let at = compose_stack_at(&frames, 3, true, 1.0);
    assert_eq!(frame, at.frame);
    assert_eq!(rows, at.rows);
}
