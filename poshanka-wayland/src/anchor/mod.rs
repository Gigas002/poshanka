//! The corner the stack is anchored to, and what that means for the layer surface.

use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Anchor;

/// Screen corner the notification stack is anchored to (`[placement].anchor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// Top left.
    TopLeft,
    /// Top right.
    TopRight,
    /// Bottom left.
    BottomLeft,
    /// Bottom right.
    BottomRight,
}

impl Corner {
    /// Parse a `[placement].anchor` value; unknown values fall back to
    /// `top-right` (mako's default corner).
    pub fn parse(anchor: &str) -> Self {
        match anchor.trim().to_ascii_lowercase().as_str() {
            "top-left" => Corner::TopLeft,
            "bottom-left" => Corner::BottomLeft,
            "bottom-right" => Corner::BottomRight,
            _ => Corner::TopRight,
        }
    }

    /// `zwlr_layer_surface_v1` anchor bits for this corner.
    pub(crate) fn anchor_bits(self) -> Anchor {
        match self {
            Corner::TopLeft => Anchor::Top | Anchor::Left,
            Corner::TopRight => Anchor::Top | Anchor::Right,
            Corner::BottomLeft => Anchor::Bottom | Anchor::Left,
            Corner::BottomRight => Anchor::Bottom | Anchor::Right,
        }
    }

    /// `(top, right, bottom, left)` margins for a card whose distance from the
    /// anchored edge (cumulative height of earlier cards, plus gaps) is
    /// `stack_offset`.
    pub fn margins(self, base_margin: u32, stack_offset: u32) -> (i32, i32, i32, i32) {
        let base = base_margin as i32;
        let offset = stack_offset as i32;
        match self {
            Corner::TopLeft => (offset, 0, 0, base),
            Corner::TopRight => (offset, base, 0, 0),
            Corner::BottomLeft => (0, 0, offset, base),
            Corner::BottomRight => (0, base, offset, 0),
        }
    }

    /// Whether the stack grows down from a top edge (vs. up from a bottom edge).
    pub fn is_top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }

    /// Whether cards should be right-aligned within the composed stack width
    /// (narrower cards hug the right edge, matching a right-anchored corner).
    pub fn is_right(self) -> bool {
        matches!(self, Corner::TopRight | Corner::BottomRight)
    }
}

#[cfg(test)]
mod tests;
