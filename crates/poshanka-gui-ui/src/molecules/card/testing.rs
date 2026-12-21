//! Fixtures for the card's tests: a style, a card, a pixel reader.

use super::{Card, CardStyle};
use crate::{IconPos, ProgressMode, TextAlign};

pub(crate) fn pixel_bgra(data: &[u8], stride: i32, x: u32, y: u32) -> [u8; 4] {
    let offset = y as usize * stride as usize + x as usize * 4;
    let mut px = [0u8; 4];
    px.copy_from_slice(&data[offset..offset + 4]);
    px
}

pub(crate) fn test_style() -> CardStyle {
    CardStyle {
        background_bgra: [0x77, 0x55, 0x28, 0xff],
        foreground_bgra: [0xff, 0xff, 0xff, 0xff],
        border_bgra: [0x99, 0x78, 0x4c, 0xff],
        progress_bgra: [0xaa, 0x88, 0x55, 0xff],
        font_name: "sans-serif".into(),
        font_size: 14.0,
        width: 300,
        height: 120,
        padding: 8,
        margin: 0,
        border_size: 2,
        border_radius: 8,
        text_alignment: TextAlign::Left,
        summary_template: "<b>{summary}</b>".into(),
        body_template: "{body}".into(),
        app_template: None,
        id_template: None,
        icon_size: 48,
        icon_position: IconPos::Left,
        icon_theme: String::new(),
        icon_default_name: String::new(),
        progress_mode: ProgressMode::Over,
        progress_height: 4,
    }
}

/// A card without icon or progress.
pub(crate) fn test_card() -> Card {
    Card {
        id: 1,
        app_id: "poshanka-test-app-id-that-does-not-exist".into(),
        summary: "Hello".into(),
        body: "This is a notification body.".into(),
        body_markup: false,
        icon: None,
        progress: None,
        desktop_entry: None,
    }
}
