use crate::measure_card;
use crate::molecules::card::testing::{pixel_bgra, test_card, test_style};
use crate::{FontContext, ProgressMode, paint_card};

#[test]
fn painted_card_has_background_pixel() {
    let style = test_style();
    let notification = test_card();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let frame = paint_card(&style, &notification, &font).expect("paint");

    // Sample just below both the icon and the text stack (whichever extends
    // further), inside the bottom padding band and above the border stroke —
    // background regardless of exactly how tall the icon/text content is.
    let content_bottom = computed
        .icon
        .as_ref()
        .map(|icon| icon.y + icon.size)
        .into_iter()
        .chain(computed.blocks.iter().map(|b| b.y + b.height))
        .fold(0.0_f64, f64::max);
    let y = ((content_bottom + 2.0) as u32).min(frame.height.saturating_sub(3));
    let px = pixel_bgra(&frame.data, frame.stride, 20, y);
    assert_eq!(px, style.background_bgra);
}

#[test]
fn painted_card_has_foreground_text_pixel() {
    let style = test_style();
    let notification = test_card();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let frame = paint_card(&style, &notification, &font).expect("paint");

    let block = &computed.blocks[0];
    let x = (block.x + 4.0) as u32;
    // Vertical middle of the line box, not a fixed offset from its top —
    // robust to how much line leading/ascent sits above the glyph ink,
    // which shifts as `block.y` moves with vertical centering.
    let y = (block.y + block.height / 2.0) as u32;
    let px = pixel_bgra(
        &frame.data,
        frame.stride,
        x.min(frame.width.saturating_sub(1)),
        y.min(frame.height.saturating_sub(1)),
    );
    assert_ne!(px, style.background_bgra);
    assert_eq!(px[3], 0xff);
}

#[test]
fn painted_card_has_progress_fill_pixel() {
    let style = test_style();
    let mut notification = test_card();
    notification.progress = Some(100);
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let frame = paint_card(&style, &notification, &font).expect("paint");

    let progress = computed.progress.expect("progress rect");
    let x = (progress.x + 4.0) as u32;
    let y = (progress.y + progress.height / 2.0) as u32;
    let px = pixel_bgra(&frame.data, frame.stride, x, y);
    assert_eq!(px, style.progress_bgra);
}

#[test]
fn painted_card_icon_placeholder_is_visible() {
    // icon_default_name is empty in test_style() (fallback disabled), so
    // with no icon sent and an app_id/desktop_entry that resolves to
    // nothing, only the plain placeholder square is left.
    let style = test_style();
    let notification = test_card();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let frame = paint_card(&style, &notification, &font).expect("paint");

    let icon = computed.icon.expect("icon rect");
    let x = (icon.x + icon.size / 2.0) as u32;
    let y = (icon.y + icon.size / 2.0) as u32;
    let px = pixel_bgra(&frame.data, frame.stride, x, y);
    assert_eq!(px, style.progress_bgra);
}

#[test]
#[cfg(feature = "icons")]
fn painted_card_uses_configured_default_icon_when_nothing_else_resolves() {
    // Neither icon.name/path/raw nor the app_id/desktop_entry fallback
    // resolve, but theme.toml's `icons.default` name does — that icon
    // should be used instead of the accent-colored placeholder square.
    let dir = tempfile::tempdir().unwrap();
    let apps_dir = dir.path().join("scalable/status");
    std::fs::create_dir_all(&apps_dir).unwrap();
    let icon_path = apps_dir.join("my-configured-default.svg");
    std::fs::write(
        &icon_path,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##,
    )
    .unwrap();

    let mut style = test_style();
    style.icon_theme = dir.path().to_string_lossy().into_owned();
    style.icon_default_name = "my-configured-default".into();
    let notification = test_card();

    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let frame = paint_card(&style, &notification, &font).expect("paint");

    let icon = computed.icon.expect("icon rect");
    let x = (icon.x + icon.size / 2.0) as u32;
    let y = (icon.y + icon.size / 2.0) as u32;
    let px = pixel_bgra(&frame.data, frame.stride, x, y);
    assert_ne!(
        px, style.progress_bgra,
        "expected the configured default icon, not the placeholder"
    );
    assert_eq!(
        (px[0], px[1], px[2], px[3]),
        (0, 0, 255, 255),
        "opaque red in BGRA order"
    );
}

#[test]
#[cfg(feature = "icons")]
fn painted_card_uses_desktop_entry_icon_instead_of_placeholder() {
    // No icon.name/path/raw was sent, but the notification has a
    // desktop_entry hint that resolves in the icon theme — that app icon
    // should be painted instead of the accent-colored placeholder square.
    let dir = tempfile::tempdir().unwrap();
    let apps_dir = dir.path().join("scalable/apps");
    std::fs::create_dir_all(&apps_dir).unwrap();
    let icon_path = apps_dir.join("some-app.svg");
    std::fs::write(
        &icon_path,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##,
    )
    .unwrap();

    let mut style = test_style();
    style.icon_theme = dir.path().to_string_lossy().into_owned();
    let mut notification = test_card();
    notification.desktop_entry = Some("some-app".into());

    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let frame = paint_card(&style, &notification, &font).expect("paint");

    let icon = computed.icon.expect("icon rect");
    let x = (icon.x + icon.size / 2.0) as u32;
    let y = (icon.y + icon.size / 2.0) as u32;
    let px = pixel_bgra(&frame.data, frame.stride, x, y);
    assert_ne!(
        px, style.progress_bgra,
        "expected the resolved app icon, not the placeholder"
    );
    assert_eq!(
        (px[0], px[1], px[2], px[3]),
        (0, 0, 255, 255),
        "opaque red in BGRA order"
    );
}

#[test]
fn progress_source_mode_replaces_background() {
    let mut style = test_style();
    style.progress_mode = ProgressMode::Source;
    style.progress_bgra = [0x00, 0x00, 0x80, 0x80]; // half-transparent red, straight alpha
    let mut notification = test_card();
    notification.progress = Some(100);
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let frame = paint_card(&style, &notification, &font).expect("paint");

    let progress = computed.progress.expect("progress rect");
    let x = (progress.x + 4.0) as u32;
    let y = (progress.y + progress.height / 2.0) as u32;
    let [b, g, r, a] = pixel_bgra(&frame.data, frame.stride, x, y);
    // Premultiplied, and the opaque background must not show through.
    assert_eq!((b, g, a), (0, 0, 0x80));
    assert!((0x3f..=0x41).contains(&r), "premultiplied red, got {r:#x}");
}

#[test]
#[cfg(feature = "icons")] // PNG encoding comes with `vello_cpu/png`
#[ignore = "writes a preview PNG for manual inspection"]
fn dump_preview_png() {
    let mut style = test_style();
    style.height = 200;
    let mut notification = test_card();
    notification.summary = "Build finished — 100% ✓".into();
    notification.body = "<i>italic</i>, <b>bold</b>, <u>underlined</u>, <s>struck</s>, <tt>mono</tt>, <span foreground='#ffaa00' size='larger'>big orange</span> H<sub>2</sub>O x<sup>2</sup> and a long tail of text that should wrap and eventually be cut off with an ellipsis once it runs past the maximum card height configured in the theme for this card".into();
    notification.body_markup = true;
    notification.progress = Some(60);
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let frame = paint_card(&style, &notification, &font).expect("paint");
    let mut rgba = frame.data.clone();
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let pixmap = vello_cpu::Pixmap::from_parts(
        rgba,
        frame.width as u16,
        frame.height as u16,
        vello_cpu::PixelMetadata::default(),
    );
    let out = std::env::var("POSHANKA_PREVIEW").unwrap_or_else(|_| "preview.png".into());
    std::fs::write(out, pixmap.into_png().unwrap()).unwrap();
}

#[test]
fn a_card_painted_at_scale_two_is_twice_the_pixels_of_the_same_card() {
    let style = test_style();
    let notification = test_card();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let one = crate::paint_computed_at(&style, &computed, &font, 1.0).expect("paint at 1");
    let two = crate::paint_computed_at(&style, &computed, &font, 2.0).expect("paint at 2");
    assert_eq!((one.width, one.height), (computed.width, computed.height));
    assert_eq!(
        (two.width, two.height),
        (computed.width * 2, computed.height * 2)
    );
    assert_eq!(two.stride, (two.width * 4) as i32);

    // The 2 px border is 4 device pixels wide at scale 2, on the left edge's middle.
    let mid = computed.height / 2;
    assert_eq!(pixel_bgra(&one.data, one.stride, 1, mid), style.border_bgra);
    assert_eq!(
        pixel_bgra(&one.data, one.stride, 2, mid),
        style.background_bgra
    );
    assert_eq!(
        pixel_bgra(&two.data, two.stride, 3, mid * 2),
        style.border_bgra
    );
    assert_eq!(
        pixel_bgra(&two.data, two.stride, 4, mid * 2),
        style.background_bgra
    );
}

#[test]
fn a_fractional_scale_rounds_the_frame_up() {
    let style = test_style();
    let notification = test_card();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    let frame = crate::paint_computed_at(&style, &computed, &font, 1.25).expect("paint");
    assert_eq!(frame.width, crate::scaled_px(computed.width, 1.25));
    assert_eq!(frame.height, crate::scaled_px(computed.height, 1.25));
    assert_eq!(frame.data.len(), (frame.width * frame.height * 4) as usize);
}
