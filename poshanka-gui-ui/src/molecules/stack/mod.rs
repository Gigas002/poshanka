//! A stack of cards composed into one image (one surface per output shows the whole
//! stack), with where each card landed, for hit-testing.

use crate::molecules::card::Frame;

/// One card's rendered frame plus its notification id, in the order they
/// should be painted top-to-bottom within the composed stack buffer.
pub struct StackedFrame {
    /// The notification's id.
    pub id: u32,
    /// Its card.
    pub frame: Frame,
    /// The card's own `[layout].margin`: transparent space on every side,
    /// outside the card (and outside its click area).
    pub margin: u32,
}

/// A card's extent within the composed stack buffer, in surface-local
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

/// Compose `frames` (already in top-to-bottom paint order) into one
/// transparent BGRA buffer, stacked with `gap` pixels between cards.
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
/// Returns the composed frame and each card's extent for hit-testing.
pub fn compose_stack(
    frames: &[StackedFrame],
    gap: u32,
    right_align: bool,
) -> (Frame, Vec<CardRow>) {
    if frames.is_empty() {
        return (
            Frame {
                width: 1,
                height: 1,
                stride: 4,
                data: vec![0u8; 4],
            },
            Vec::new(),
        );
    }

    let slot = |size: u32, margin: u32| size.saturating_add(margin.saturating_mul(2));
    let width = frames
        .iter()
        .map(|f| slot(f.frame.width, f.margin))
        .max()
        .unwrap_or(1)
        .max(1);
    let heights: Vec<u32> = frames
        .iter()
        .map(|f| slot(f.frame.height, f.margin))
        .collect();
    let offsets = stack_offsets(&heights, gap, 0);
    let height = offsets
        .last()
        .zip(heights.last())
        .map(|(&off, &h)| off + h)
        .unwrap_or(0)
        .max(1);

    let stride = (i64::from(width) * 4) as i32;
    let mut data = vec![0u8; (i64::from(stride) * i64::from(height)) as usize];
    let mut rows = Vec::with_capacity(frames.len());

    for (sf, &y) in frames.iter().zip(&offsets) {
        let card_w = sf.frame.width;
        let card_h = sf.frame.height;
        let slot_x = if right_align {
            width.saturating_sub(slot(card_w, sf.margin))
        } else {
            0
        };
        let x = slot_x + sf.margin;
        let y = y + sf.margin;

        let row_bytes = card_w as usize * 4;
        let src_stride = sf.frame.stride as usize;
        for row in 0..card_h as usize {
            let src_off = row * src_stride;
            let dst_off = (y as usize + row) * stride as usize + x as usize * 4;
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

    (
        Frame {
            width,
            height,
            stride,
            data,
        },
        rows,
    )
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
