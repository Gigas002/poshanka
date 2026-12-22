//! A stack of cards composed into one image (one surface per output shows the whole
//! stack), with where each card landed, for hit-testing.

use crate::molecules::card::{Frame, scaled_px};

/// One card's rendered frame plus its notification id, in the order they
/// should be painted top-to-bottom within the composed stack buffer.
pub struct StackedFrame {
    /// The notification's id.
    pub id: u32,
    /// Its card, painted at the scale the stack is composed at.
    pub frame: Frame,
    /// The card's size in logical pixels (the frame's at scale 1).
    pub size: (u32, u32),
    /// The card's own `[layout].margin`: transparent space on every side,
    /// outside the card (and outside its click area).
    pub margin: u32,
}

/// A card's extent within the composed stack, in surface-local logical
/// pixels — used for pointer/touch hit-testing against the single surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardRow {
    /// The notification's id.
    pub id: u32,
    /// Left edge.
    pub x_start: u32,
    /// Right edge, exclusive.
    pub x_end: u32,
    /// Top edge.
    pub y_start: u32,
    /// Bottom edge, exclusive.
    pub y_end: u32,
}

/// A stack composed at one scale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedStack {
    /// The pixels, [`scaled_px`] of the logical size.
    pub frame: Frame,
    /// Logical width.
    pub width: u32,
    /// Logical height.
    pub height: u32,
    /// Each card's extent, in logical pixels.
    pub rows: Vec<CardRow>,
}

/// [`compose_stack_at`] at scale 1, where frames and logical sizes are the same.
pub fn compose_stack(
    frames: &[StackedFrame],
    gap: u32,
    right_align: bool,
) -> (Frame, Vec<CardRow>) {
    let composed = compose_stack_at(frames, gap, right_align, 1.0);
    (composed.frame, composed.rows)
}

/// Compose `frames` (already in top-to-bottom paint order, each painted at
/// `scale`) into one transparent BGRA buffer, stacked with `gap` logical
/// pixels between cards.
///
/// Each card occupies a slot with its `margin` on every side; `gap` separates
/// slots, so two neighbours are `margin + gap + margin` apart, and a card's
/// margin also sets it off from the screen edges (on top of
/// `[placement].margin`). Margins come from each card's own style, so app and
/// urgency overrides can give single cards more room.
///
/// Slots narrower than the composed width are left-aligned (`right_align =
/// false`, for left-anchored stacks) or right-aligned (`right_align = true`,
/// for right-anchored stacks) — matching mako's per-corner alignment.
///
/// The layout is in logical pixels; each card lands at its logical position
/// times `scale`, rounded to a whole pixel.
pub fn compose_stack_at(
    frames: &[StackedFrame],
    gap: u32,
    right_align: bool,
    scale: f64,
) -> ComposedStack {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    if frames.is_empty() {
        let side = scaled_px(1, scale).max(1);
        return ComposedStack {
            frame: Frame {
                width: side,
                height: side,
                stride: (side * 4) as i32,
                data: vec![0u8; (side * side * 4) as usize],
            },
            width: 1,
            height: 1,
            rows: Vec::new(),
        };
    }

    let slot = |size: u32, margin: u32| size.saturating_add(margin.saturating_mul(2));
    let width = frames
        .iter()
        .map(|f| slot(f.size.0, f.margin))
        .max()
        .unwrap_or(1)
        .max(1);
    let heights: Vec<u32> = frames.iter().map(|f| slot(f.size.1, f.margin)).collect();
    let offsets = stack_offsets(&heights, gap, 0);
    let height = offsets
        .last()
        .zip(heights.last())
        .map(|(&off, &h)| off + h)
        .unwrap_or(0)
        .max(1);

    let (px_w, px_h) = (scaled_px(width, scale), scaled_px(height, scale));
    let stride = (i64::from(px_w) * 4) as i32;
    let mut data = vec![0u8; (i64::from(stride) * i64::from(px_h)) as usize];
    let mut rows = Vec::with_capacity(frames.len());

    for (sf, &y) in frames.iter().zip(&offsets) {
        let (card_w, card_h) = sf.size;
        let slot_x = if right_align {
            width.saturating_sub(slot(card_w, sf.margin))
        } else {
            0
        };
        let x = slot_x + sf.margin;
        let y = y + sf.margin;

        // In pixels, clipped to the buffer: a frame is rounded up, its place rounded.
        let to_px = |v: u32| (f64::from(v) * scale).round() as usize;
        let (px_x, px_y) = (to_px(x), to_px(y));
        let copy_w = (sf.frame.width as usize).min((px_w as usize).saturating_sub(px_x));
        let copy_h = (sf.frame.height as usize).min((px_h as usize).saturating_sub(px_y));
        let row_bytes = copy_w * 4;
        let src_stride = sf.frame.stride as usize;
        for row in 0..copy_h {
            let src_off = row * src_stride;
            let dst_off = (px_y + row) * stride as usize + px_x * 4;
            data[dst_off..dst_off + row_bytes]
                .copy_from_slice(&sf.frame.data[src_off..src_off + row_bytes]);
        }

        rows.push(CardRow {
            id: sf.id,
            x_start: x,
            x_end: x + card_w,
            y_start: y,
            y_end: y + card_h,
        });
    }

    ComposedStack {
        frame: Frame {
            width: px_w,
            height: px_h,
            stride,
            data,
        },
        width,
        height,
        rows,
    }
}

/// Cumulative margin-from-edge offset for each card, in stacking order.
///
/// `heights[i]` is the pixel height of the i-th card (in provider order, which
/// is treated as the visual stacking order). The returned offset is the
/// distance from the anchored edge to that card's near edge: the first card
/// sits `base_margin` px from the corner, and each following card is pushed
/// out by the sum of the previous cards' heights plus one `gap` each.
pub fn stack_offsets(heights: &[u32], gap: u32, base_margin: u32) -> Vec<u32> {
    let mut offsets = Vec::with_capacity(heights.len());
    let mut acc = base_margin;
    for &h in heights {
        offsets.push(acc);
        acc = acc.saturating_add(h).saturating_add(gap);
    }
    offsets
}

#[cfg(test)]
mod tests;
