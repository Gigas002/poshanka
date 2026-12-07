use super::*;
use crate::testing::notification;

fn row(id: u32, y_start: u32, y_end: u32) -> CardRow {
    CardRow {
        id,
        x_start: 10,
        x_end: 310,
        y_start,
        y_end,
    }
}

fn screen() -> StackScreen {
    let mut screen = StackScreen::new(Corner::TopRight, 10);
    let mut with_actions = notification(2, "two");
    with_actions.has_actions = true;
    screen.replace(vec![notification(1, "one"), with_actions]);
    screen.laid_out(vec![row(1, 0, 40), row(2, 50, 90)]);
    screen
}

fn click(button: Button, x: f64, y: f64) -> Event {
    Event::Click { button, x, y }
}

#[test]
fn a_left_click_closes_a_card_or_activates_one_with_actions() {
    let screen = screen();
    assert_eq!(
        screen.gesture(click(Button::Left, 100.0, 20.0)),
        Some(ProviderAction::Close(1))
    );
    assert_eq!(
        screen.gesture(click(Button::Left, 100.0, 60.0)),
        Some(ProviderAction::Activate(2))
    );
}

#[test]
fn other_buttons_and_touches_are_reported_as_input() {
    let screen = screen();
    assert_eq!(
        screen.gesture(click(Button::Right, 100.0, 20.0)),
        Some(ProviderAction::Input(1, "button_right"))
    );
    assert_eq!(
        screen.gesture(click(Button::Middle, 100.0, 60.0)),
        Some(ProviderAction::Input(2, "button_middle"))
    );
    assert_eq!(
        screen.gesture(Event::Touch { x: 10.0, y: 0.0 }),
        Some(ProviderAction::Input(1, "touch"))
    );
}

#[test]
fn gestures_off_the_cards_do_nothing() {
    let screen = screen();
    for (x, y) in [
        (100.0, 45.0), // the gap
        (5.0, 20.0),   // the margin beside a card
        (310.0, 20.0), // its right edge is outside
        (100.0, 90.0), // so is its bottom
        (-1.0, 20.0),  // before the image
        (100.0, -0.5), // above it
    ] {
        assert_eq!(
            screen.gesture(click(Button::Left, x, y)),
            None,
            "({x}, {y})"
        );
        assert_eq!(screen.gesture(Event::Touch { x, y }), None, "({x}, {y})");
    }
}

#[test]
fn nothing_laid_out_means_nothing_to_hit() {
    let mut screen = screen();
    screen.laid_out(Vec::new());
    assert_eq!(screen.gesture(click(Button::Left, 100.0, 20.0)), None);
    assert_eq!(screen.notifications().len(), 2);
}
