use std::collections::VecDeque;

use poshanka_wayland::{Button, Corner};

use super::*;
use crate::testing::{FakeDisplay, FakeFeed, FakeProvider, FakeStyles, Shown, notification};

struct Run {
    display: FakeDisplay,
    feed: FakeFeed,
    provider: FakeProvider,
    styles: FakeStyles,
}

impl Run {
    fn new(wakes: Vec<Wake>, batches: Vec<Vec<FeedSignal>>) -> Self {
        Self {
            display: FakeDisplay {
                wakes: wakes.into_iter().map(Ok).collect(),
                ..FakeDisplay::default()
            },
            feed: FakeFeed {
                batches: VecDeque::from(batches),
            },
            provider: FakeProvider::default(),
            styles: FakeStyles::default(),
        }
    }

    fn go(&mut self, screen: &mut StackScreen) -> Result<(), Error> {
        run(
            screen,
            Ports {
                display: &mut self.display,
                feed: &mut self.feed,
                provider: &mut self.provider,
                styles: &mut self.styles,
            },
        )
    }
}

fn wake(events: Vec<Event>) -> Wake {
    Wake {
        stop: false,
        events,
        rescaled: false,
    }
}

fn click(button: Button, x: f64, y: f64) -> Event {
    Event::Click { button, x, y }
}

#[test]
fn the_first_list_is_shown_and_clicks_reach_the_provider() {
    let mut screen = StackScreen::new(Corner::TopRight, 10);
    screen.replace(vec![notification(1, "one"), notification(2, "two")]);
    let mut run = Run::new(
        vec![
            wake(vec![click(Button::Left, 150.0, 5.0)]),
            wake(vec![
                click(Button::Right, 150.0, 5.0),
                click(Button::Left, 150.0, 9999.0),
            ]),
        ],
        Vec::new(),
    );
    run.go(&mut screen).unwrap();
    let Some(Shown::Image(300, height)) = run.display.shown.first().cloned() else {
        panic!("{:?}", run.display.shown)
    };
    assert!(height > 10, "two cards and a gap");
    assert_eq!(run.display.shown.len(), 1, "nothing changed after");
    assert_eq!(
        run.provider.sent,
        [
            ProviderAction::Close(1),
            ProviderAction::Input(1, "button_right")
        ]
    );
}

#[test]
fn the_feed_s_news_is_shown_and_a_reload_restyles() {
    let mut screen = StackScreen::new(Corner::BottomLeft, 0);
    let mut run = Run::new(
        vec![wake(Vec::new()), wake(Vec::new()), wake(Vec::new())],
        vec![
            // Before the first wait: one card.
            vec![FeedSignal::Items(vec![notification(1, "one")])],
            // After the first: nothing new, nothing drawn.
            Vec::new(),
            // After the second: a reload.
            vec![FeedSignal::Reload],
            // After the third: none left.
            vec![FeedSignal::Items(Vec::new())],
        ],
    );
    run.go(&mut screen).unwrap();
    assert_eq!(run.styles.reloads, 1);
    assert_eq!(run.display.shown.len(), 3, "{:?}", run.display.shown);
    assert!(matches!(run.display.shown[0], Shown::Image(300, _)));
    assert_eq!(run.display.shown[1], run.display.shown[0]);
    assert_eq!(run.display.shown[2], Shown::Hidden);
    assert!(screen.notifications().is_empty());
}

#[test]
fn nothing_to_show_hides_and_clicks_find_no_card() {
    let mut screen = StackScreen::new(Corner::TopLeft, 0);
    let mut run = Run::new(vec![wake(vec![click(Button::Left, 1.0, 1.0)])], Vec::new());
    run.go(&mut screen).unwrap();
    assert_eq!(run.display.shown, [Shown::Hidden]);
    assert!(run.provider.sent.is_empty());
}

#[test]
fn a_failing_display_ends_the_loop_with_its_error() {
    let mut screen = StackScreen::new(Corner::TopLeft, 0);
    let mut run = Run::new(Vec::new(), Vec::new());
    run.display.wakes.push_back(Err(Error::Overlay(
        poshanka_wayland::OverlayError::Protocol("read failed: gone".into()),
    )));
    let err = run.go(&mut screen).unwrap_err();
    assert_eq!(err.to_string(), "Wayland protocol error: read failed: gone");
}

#[test]
fn a_rescale_draws_the_stack_again_at_the_display_s_scales() {
    let mut screen = StackScreen::new(Corner::TopRight, 10);
    screen.replace(vec![notification(1, "one")]);
    let mut run = Run::new(
        vec![
            wake(Vec::new()),
            Wake {
                rescaled: true,
                ..wake(Vec::new())
            },
        ],
        Vec::new(),
    );
    run.display.scales = vec![Scale::from_integer(2)];
    run.go(&mut screen).unwrap();
    // Drawn at the start and after the rescale, not after the plain wake.
    assert_eq!(run.display.shown.len(), 2, "{:?}", run.display.shown);
    let scene = run.display.image.as_ref().unwrap();
    let [(scale, image)] = &scene.images[..] else {
        panic!("one image");
    };
    assert_eq!(*scale, Scale::from_integer(2));
    assert_eq!(image.width, scene.width * 2);
}
