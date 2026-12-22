//! poshanka end to end in a headless sway (see `common`).

mod common;

use common::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, Poshanka, card_origin, notification};

/// A point inside the `index`th card.
fn inside(index: u32) -> (u32, u32) {
    let (x, y) = card_origin(index);
    (x + 100, y + 20)
}

#[test]
fn a_left_click_closes_a_card_or_runs_its_action() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start(&sway);
    let mut pointer = poshanka.pointer(&sway);
    poshanka.show(&[
        notification(1, "plain", ""),
        notification(2, "with actions", r#""has_actions": true"#),
    ]);

    let (x, y) = inside(0);
    pointer.click_at(x, y, BTN_LEFT);
    poshanka.wait_for_call("close 1");

    let (x, y) = inside(1);
    pointer.click_at(x, y, BTN_LEFT);
    poshanka.wait_for_call("activate 2");
}

#[test]
fn right_and_middle_clicks_are_reported_as_input() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start(&sway);
    let mut pointer = poshanka.pointer(&sway);
    poshanka.show(&[notification(5, "hello", "")]);

    let (x, y) = inside(0);
    pointer.click_at(x, y, BTN_RIGHT);
    poshanka.wait_for_call("input 5 button_right");
    pointer.click_at(x, y, BTN_MIDDLE);
    poshanka.wait_for_call("input 5 button_middle");
}

#[test]
fn clicks_between_cards_do_nothing() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start(&sway);
    let mut pointer = poshanka.pointer(&sway);
    poshanka.show(&[notification(1, "a", ""), notification(2, "b", "")]);

    // In the gap between the two cards, then on the second one.
    let (x, y) = card_origin(1);
    pointer.click_at(x + 100, y - common::GAP / 2, BTN_LEFT);
    pointer.click_at(x + 100, y + 20, BTN_LEFT);
    poshanka.wait_for_call("close 2");
    assert!(
        !poshanka.calls().contains("close 1"),
        "{}",
        poshanka.calls()
    );
}

#[test]
fn the_initial_list_is_used_before_the_feed_says_anything() {
    let sway = sway_or_skip!();
    let dir = tempfile::tempdir().unwrap();
    // The list is read from `list.json` beside the fake notredctl, which
    // `Poshanka::start` creates; write it first by starting in two steps.
    let config =
        common::CONFIG.replace("{dir}/notredctl", &format!("{}/ctl", dir.path().display()));
    std::fs::write(
        dir.path().join("ctl"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}/calls.log'\n[ \"$1\" = list ] && echo '[{}]'\nexit 0\n",
            dir.path().display(),
            notification(7, "from list", ""),
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        dir.path().join("ctl"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();

    let mut poshanka = Poshanka::start_with(&sway, &config, common::THEME, &[]);
    poshanka.wait_for_log("the initial list", "initial provider list count=1");
    let mut pointer = poshanka.pointer(&sway);
    poshanka.wait_for_log("the paint", "stack painted");
    let (x, y) = inside(0);
    pointer.click_at(x, y, BTN_LEFT);
    common::wait_for("close 7", || {
        std::fs::read_to_string(dir.path().join("calls.log"))
            .ok()?
            .lines()
            .any(|l| l == "close 7")
            .then_some(())
    });
}

#[test]
fn a_lone_card_is_drawn_and_cleared() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start(&sway);
    poshanka.show(&[notification(1, "only one", "")]);
    let card = common::wait_for_card(&sway, 0, true);
    assert_eq!(card.pixel(0, common::CARD_H / 2), common::BORDER);

    poshanka.update(&[]);
    common::wait_for_card(&sway, 0, false);

    // A new surface after the stack was empty.
    poshanka.show(&[notification(2, "again", "")]);
    common::wait_for_card(&sway, 0, true);
}

#[test]
fn every_card_of_a_stack_is_drawn() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start(&sway);
    poshanka.show(&[
        notification(1, "a", ""),
        notification(2, "b", ""),
        notification(3, "c", ""),
    ]);
    for index in 0..3 {
        common::wait_for_card(&sway, index, true);
    }
    // The gaps between cards stay clear.
    let (x, y) = card_origin(1);
    let gap = sway.screenshot(x, y - common::GAP, common::CARD_W, common::GAP);
    assert_eq!(gap.count(common::CARD_BG), 0);
}

/// Every repaint takes a buffer from the one shm pool; each must be given back to the
/// compositor, or it keeps their memory for as long as poshanka runs.
#[test]
fn buffers_and_pools_are_destroyed_after_use() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start_with(
        &sway,
        common::CONFIG,
        common::THEME,
        &[("WAYLAND_DEBUG", "1")],
    );
    for i in 0..20 {
        poshanka.show(&[notification(1, &format!("update {i}"), "")]);
    }
    poshanka.update(&[]);
    let log = poshanka.log();
    let requests = |object: &str, request: &str| {
        log.lines()
            .filter(|l| l.contains(&format!("-> {object}@")) && l.contains(request))
            .count()
    };
    let created = requests("wl_shm_pool", ".create_buffer(");
    assert!(created >= 20, "{created} buffers created");
    // One pool for them all; buffers destroyed once the compositor releases them, or
    // with their surface.
    assert_eq!(requests("wl_shm", ".create_pool("), 1, "one pool");
    let destroyed = requests("wl_buffer", ".destroy()");
    assert_eq!(
        destroyed, created,
        "{destroyed} of {created} buffers destroyed"
    );
}

/// Updates that resize the stack faster than the compositor answers: the
/// answer to an older size must not replace the newest frame.
#[test]
fn a_burst_of_updates_ends_with_every_card_drawn() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start(&sway);
    let mut items = Vec::new();
    // 12 cards: all on the 720 px output.
    for round in 0..2 {
        for i in 1..=6 {
            items.push(notification(round * 6 + i, "burst", ""));
            poshanka.send(&format!(
                r#"{{"v": 1, "type": "event", "event": {{"kind": "update", "items": [{}]}}}}"#,
                items.join(", ")
            ));
        }
        let n = items.len() as u32;
        for index in [0, n / 2, n - 1] {
            common::wait_for_card(&sway, index, true);
        }
    }
}

/// One-channel image data used to index past the pixel buffer and crash
/// poshanka; now the card falls back to another icon.
#[test]
fn an_unreadable_image_does_not_crash_poshanka() {
    let sway = sway_or_skip!();
    let theme = common::THEME.replace("size = 0", "size = 16");
    let mut poshanka = Poshanka::start_with(&sway, common::CONFIG, &theme, &[]);
    let icon = r#""icon": {"width": 4, "height": 4, "rowstride": 4, "has_alpha": false, "bits_per_sample": 8, "channels": 1, "data": "AAAAAAAAAAAAAAAAAAAAAA=="}"#;
    poshanka.show(&[notification(1, "gray avatar", icon)]);
    common::wait_for_card(&sway, 0, true);
    assert!(
        poshanka.try_wait().is_none(),
        "poshanka exited:\n{}",
        poshanka.log()
    );
}

const RELOAD: &str = r#"{"v": 1, "type": "event", "event": {"kind": "reload"}}"#;

#[test]
fn a_reload_event_applies_the_changed_theme_and_keeps_a_broken_one_out() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start(&sway);
    poshanka.show(&[notification(1, "x", "")]);
    common::wait_for_card(&sway, 0, true);

    let theme = poshanka.path("theme.toml");
    std::fs::write(&theme, common::THEME.replace("#204060ff", "#406020ff")).unwrap();
    poshanka.send(RELOAD);
    poshanka.wait_for_log("the reload", "reloaded poshanka config/theme");
    poshanka.show(&[notification(1, "x", "")]);
    let (x, y) = card_origin(0);
    common::wait_for("the new background", || {
        (sway
            .screenshot(x, y, common::CARD_W, common::CARD_H)
            .count([0x40, 0x60, 0x20])
            > 0)
        .then_some(())
    });

    std::fs::write(&theme, "[font]\nname = 3\n").unwrap();
    poshanka.send(RELOAD);
    poshanka.wait_for_log("the failed reload", "keeping previous settings");
    poshanka.show(&[notification(1, "y", "")]);
    common::wait_for("the kept background", || {
        (sway
            .screenshot(x, y, common::CARD_W, common::CARD_H)
            .count([0x40, 0x60, 0x20])
            > 0)
        .then_some(())
    });
}

#[test]
fn urgency_overrides_change_the_card() {
    let sway = sway_or_skip!();
    let config = common::CONFIG.replace(
        "theme = \"theme.toml\"",
        "theme = \"theme.toml\"\noverrides = [\"critical/config.toml\"]",
    );
    let mut poshanka = Poshanka::start_with_files(
        &sway,
        &config,
        common::THEME,
        &[],
        &[
            (
                "critical/config.toml",
                "[override]\ntype = \"urgency\"\nlevel = \"critical\"\n[paths]\ntheme = \"theme.toml\"\n",
            ),
            (
                "critical/theme.toml",
                "[colors]\nbackground = \"#802020\"\n",
            ),
        ],
    );

    poshanka.show(&[
        notification(1, "normal", ""),
        notification(2, "urgent", "").replace("\"normal\"", "\"critical\""),
    ]);
    let normal = common::wait_for_card(&sway, 0, true);
    assert_eq!(normal.count([0x80, 0x20, 0x20]), 0);
    let (x, y) = card_origin(1);
    common::wait_for("the critical background", || {
        (sway
            .screenshot(x, y, common::CARD_W, common::CARD_H)
            .count([0x80, 0x20, 0x20])
            > 0)
        .then_some(())
    });
}

#[test]
fn an_output_filter_picks_the_output_by_name() {
    let sway = sway_or_skip!();
    let config = common::CONFIG.replace("output = \"\"", "output = \"NOT-THERE\"");
    let mut poshanka = Poshanka::start_with(&sway, &config, common::THEME, &[]);
    poshanka.update(&[notification(1, "nowhere", "")]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!poshanka.log().contains("stack painted"));
    let (x, y) = card_origin(0);
    assert_eq!(
        sway.screenshot(x, y, common::CARD_W, common::CARD_H)
            .count(common::CARD_BG),
        0
    );
    drop(poshanka);

    let config = common::CONFIG.replace("output = \"\"", "output = \"HEADLESS-1\"");
    let mut poshanka = Poshanka::start_with(&sway, &config, common::THEME, &[]);
    poshanka.show(&[notification(1, "here", "")]);
    common::wait_for_card(&sway, 0, true);
}

#[test]
fn layout_margin_sets_a_card_off_and_is_not_clickable() {
    const M: u32 = 20;
    let sway = sway_or_skip!();
    let theme = common::THEME.replace("margin = 0", &format!("margin = {M}"));
    let mut poshanka = Poshanka::start_with(&sway, common::CONFIG, &theme, &[]);
    let mut pointer = poshanka.pointer(&sway);
    poshanka.show(&[notification(1, "a", ""), notification(2, "b", "")]);

    // The first card's top-right corner (its border; the outermost column is
    // antialiased) is M px in from the screen's corner, and the margin around
    // it stays clear.
    let corner = common::wait_for("the first card M px from the corner", || {
        let img = sway.screenshot(common::WIDTH - 2 * M, 0, 2 * M, 2 * M);
        (img.pixel(M - 2, M) == common::BORDER).then_some(img)
    });
    assert_eq!(corner.pixel(M, M), common::SCREEN_BG);
    assert_eq!(corner.pixel(M - 1, M - 1), common::SCREEN_BG);

    // The second card starts after both margins and the gap.
    let second_y = M + common::CARD_H + M + common::GAP + M;
    let between = sway.screenshot(common::WIDTH - 2 * M, second_y - 1, 2 * M, 2);
    assert_eq!(between.pixel(M - 2, 0), common::SCREEN_BG);
    assert_eq!(between.pixel(M - 2, 1), common::BORDER);

    // A click in the margin hits nothing; one on the card closes it.
    pointer.click_at(common::WIDTH - M / 2, M + 20, BTN_LEFT);
    pointer.click_at(common::WIDTH - M - 100, second_y + 20, BTN_LEFT);
    poshanka.wait_for_call("close 2");
    assert!(
        !poshanka.calls().contains("close 1"),
        "{}",
        poshanka.calls()
    );
}

/// In 2 × 2 pixel blocks of `img`, how many are not one color. A buffer drawn at 1x and
/// scaled up to 2x (sway's nearest filter at integer scales) has none.
fn mixed_blocks(img: &common::Image) -> usize {
    (0..img.height / 2)
        .flat_map(|by| (0..img.width / 2).map(move |bx| (bx * 2, by * 2)))
        .filter(|&(x, y)| {
            let p = img.pixel(x, y);
            p != img.pixel(x + 1, y) || p != img.pixel(x, y + 1) || p != img.pixel(x + 1, y + 1)
        })
        .count()
}

#[test]
fn at_scale_two_the_stack_is_drawn_at_twice_the_pixels() {
    let sway = sway_or_skip!();
    sway.set_scale("2");
    let mut poshanka = Poshanka::start(&sway);
    poshanka.show(&[notification(1, "sharp text at scale two", "")]);

    // The layout is 640 wide: the card's logical place at the top-right corner.
    let x = common::WIDTH / 2 - common::CARD_W;
    let img = common::wait_for("the card drawn at 2x", || {
        let img = sway.screenshot(x, 0, common::CARD_W, common::CARD_H);
        (img.count(common::CARD_BG) > 0 && mixed_blocks(&img) > 0).then_some(img)
    });
    assert_eq!(
        (img.width, img.height),
        (common::CARD_W * 2, common::CARD_H * 2)
    );
    // The card's left border, 2 logical pixels: 4 device pixels, then the background.
    let y = common::CARD_H;
    assert_eq!(img.pixel(3, y), common::BORDER);
    assert_eq!(img.pixel(4, y), common::CARD_BG);
}

#[test]
fn sigterm_ends_poshanka_cleanly() {
    let sway = sway_or_skip!();
    let mut poshanka = Poshanka::start(&sway);
    poshanka.show(&[notification(1, "a", "")]);
    common::wait_for_card(&sway, 0, true);

    let status = poshanka.terminate();
    assert!(status.success(), "{status}; log:\n{}", poshanka.log());
}
