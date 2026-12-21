use poshanka_core::{IconRef, RawIconData};
use poshanka_wayland::Corner;

use super::*;
use crate::testing::{FakeStyles, notification};

#[test]
fn every_notification_becomes_a_styled_card_in_order() {
    let mut screen = StackScreen::new(Corner::BottomLeft, 7);
    screen.replace(vec![notification(3, "three"), notification(1, "one")]);
    let vm = build(&screen, &mut FakeStyles::default());
    assert_eq!(vm.cards.iter().map(|c| c.id).collect::<Vec<_>>(), [3, 1]);
    assert_eq!(vm.cards[0].style.width, 300);
    assert_eq!(vm.cards[1].card.summary, "one");
    assert_eq!((vm.top, vm.right, vm.gap), (false, false, 7));

    let vm = build(
        &StackScreen::new(Corner::TopRight, 0),
        &mut FakeStyles::default(),
    );
    assert!(vm.cards.is_empty());
    assert_eq!((vm.top, vm.right), (true, true));
}

#[test]
fn a_card_shows_the_notification_s_content() {
    let mut view = notification(9, "sum");
    view.body = "<b>b</b>".into();
    view.body_markup = true;
    view.progress = Some(40);
    view.desktop_entry = Some("org.app".into());
    view.icon = Some(IconRef {
        name: Some("mail".into()),
        path: Some("/x.png".into()),
        raw: Some(RawIconData {
            width: 2,
            height: 1,
            rowstride: 8,
            has_alpha: true,
            bits_per_sample: 8,
            channels: 4,
            data_base64: "AAAAAAAAAAA=".into(),
        }),
    });
    let card = card(&view);
    assert_eq!(
        (card.id, card.app_id.as_str(), card.summary.as_str()),
        (9, "app", "sum")
    );
    assert_eq!((card.body.as_str(), card.body_markup), ("<b>b</b>", true));
    assert_eq!(card.progress, Some(40));
    assert_eq!(card.desktop_entry.as_deref(), Some("org.app"));
    let icon = card.icon.unwrap();
    assert_eq!(
        (icon.name.as_deref(), icon.path.as_deref()),
        (Some("mail"), Some("/x.png"))
    );
    let raw = icon.raw.unwrap();
    assert_eq!(
        (raw.width, raw.height, raw.rowstride, raw.has_alpha),
        (2, 1, 8, true)
    );
    assert_eq!((raw.bits_per_sample, raw.channels), (8, 4));
    assert_eq!(raw.data_base64, "AAAAAAAAAAA=");
}
