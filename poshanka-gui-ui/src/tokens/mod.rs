//! The design's values: colors, as hex strings (`#RRGGBBAA`, alpha last, or `#RRGGBB` for
//! opaque) turned into the BGRA bytes frames use, and the style's choices: how text is
//! aligned, where the icon sits, how the progress bar is drawn.

use thiserror::Error;

/// Why a color string isn't one.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ParseHexRgbaError {
    /// Not a `#` and 6 or 8 digits.
    #[error("expected `#RRGGBB` or `#RRGGBBAA` (a `#` and 6 or 8 hex digits)")]
    InvalidFormat,
    /// A digit that isn't hex.
    #[error("non-hex digit in color string")]
    InvalidDigit,
}

/// Parse `#RRGGBBAA`, or `#RRGGBB` (opaque), into `[r, g, b, a]` with each
/// channel `0..=255`.
pub fn parse_hex_rgba(s: &str) -> Result<[u8; 4], ParseHexRgbaError> {
    let s = s.trim();
    let hex = s
        .strip_prefix('#')
        .ok_or(ParseHexRgbaError::InvalidFormat)?;
    if hex.len() != 6 && hex.len() != 8 {
        return Err(ParseHexRgbaError::InvalidFormat);
    }
    if !hex.as_bytes().iter().all(|b| b.is_ascii_hexdigit()) {
        return Err(ParseHexRgbaError::InvalidDigit);
    }
    let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| ParseHexRgbaError::InvalidDigit)?;
    let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| ParseHexRgbaError::InvalidDigit)?;
    let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| ParseHexRgbaError::InvalidDigit)?;
    let a = match hex.get(6..8) {
        Some(a) => u8::from_str_radix(a, 16).map_err(|_| ParseHexRgbaError::InvalidDigit)?,
        None => 0xff,
    };
    Ok([r, g, b, a])
}

/// Reorder `[r, g, b, a]` → `[b, g, r, a]` for common Wayland SHM `ARGB8888` buffers.
#[inline]
pub fn rgba_to_bgra(rgba: [u8; 4]) -> [u8; 4] {
    let [r, g, b, a] = rgba;
    [b, g, r, a]
}

/// Parse `#RRGGBBAA` or `#RRGGBB` and return **BGRA** byte order
/// (`[b, g, r, a]`).
pub fn parse_hex_rgba_to_bgra(s: &str) -> Result<[u8; 4], ParseHexRgbaError> {
    Ok(rgba_to_bgra(parse_hex_rgba(s)?))
}

/// How a card's lines sit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextAlign {
    /// Flush left.
    Left,
    /// Centered.
    Center,
    /// Flush right.
    Right,
}

/// Where a card's icon sits, beside or above or below the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconPos {
    /// Left of the text.
    Left,
    /// Right of the text.
    Right,
    /// Above it.
    Top,
    /// Below it.
    Bottom,
}

/// How the progress bar meets the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgressMode {
    /// Blended over the card.
    Over,
    /// Replacing the card's pixels.
    Source,
}

#[cfg(test)]
mod tests;
