//! Fakes at the loop's ports and fixtures for the tests: a display that records what it
//! showed and wakes the loop from a script, a feed of prepared batches, a provider that
//! records what it was asked, a fixed style, notifications.

use std::collections::VecDeque;

use poshanka_core::{FeedSignal, NotificationView, Urgency};
use poshanka_gui_ui::{CardStyle, IconPos, ProgressMode, TextAlign};
use poshanka_wayland::{Scale, Scene};

use crate::error::Error;
use crate::screens::stack::ProviderAction;
use crate::ui::{Display, Feed, Provider, StyleSource, Wake};

/// A notification: app `app`, summary `summary`, body `body N`.
pub fn notification(id: u32, summary: &str) -> NotificationView {
    NotificationView {
        id,
        app_id: "app".into(),
        summary: summary.into(),
        body: format!("body {id}"),
        urgency: Urgency::Normal,
        timeout_ms: Some(0),
        has_actions: false,
        icon: None,
        progress: None,
        category: None,
        desktop_entry: None,
        body_markup: false,
    }
}

/// A 300-pixel-wide card at most 40 high, without icons.
pub fn style() -> CardStyle {
    CardStyle {
        background_bgra: [0x60, 0x40, 0x20, 0xff],
        foreground_bgra: [0xff, 0xff, 0xff, 0xff],
        border_bgra: [0x00, 0x00, 0xff, 0xff],
        progress_bgra: [0x00, 0xff, 0x00, 0xff],
        font_name: "sans-serif".into(),
        font_size: 11.0,
        width: 300,
        height: 40,
        padding: 4,
        margin: 0,
        border_size: 2,
        border_radius: 0,
        text_alignment: TextAlign::Left,
        summary_template: "<b>{summary}</b>".into(),
        body_template: "{body}".into(),
        app_template: None,
        id_template: None,
        icon_size: 0,
        icon_position: IconPos::Left,
        icon_theme: String::new(),
        icon_default_name: String::new(),
        progress_mode: ProgressMode::Over,
        progress_height: 4,
    }
}

/// What a [`FakeDisplay`] was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// An image of this size.
    Image(u32, u32),
    /// Nothing.
    Hidden,
}

/// A display that records what it shows and wakes the loop as scripted, then stops it.
#[derive(Default)]
pub struct FakeDisplay {
    /// What each wait returns, in order; then `stop`.
    pub wakes: VecDeque<Result<Wake, Error>>,
    /// What it was asked to show, in order.
    pub shown: Vec<Shown>,
    /// The last scene.
    pub image: Option<Scene>,
    /// The scales it says to draw at; 1× when empty.
    pub scales: Vec<Scale>,
}

impl Display for FakeDisplay {
    fn show(&mut self, scene: Scene) {
        self.shown.push(Shown::Image(scene.width, scene.height));
        self.image = Some(scene);
    }

    fn scales(&self) -> Vec<Scale> {
        if self.scales.is_empty() {
            vec![Scale::ONE]
        } else {
            self.scales.clone()
        }
    }

    fn hide(&mut self) {
        self.shown.push(Shown::Hidden);
        self.image = None;
    }

    fn wait(&mut self) -> Result<Wake, Error> {
        self.wakes.pop_front().unwrap_or_else(|| {
            Ok(Wake {
                stop: true,
                ..Wake::default()
            })
        })
    }
}

/// A feed that hands over one prepared batch per call.
#[derive(Default)]
pub struct FakeFeed {
    /// The batches, in order; then nothing.
    pub batches: VecDeque<Vec<FeedSignal>>,
}

impl Feed for FakeFeed {
    fn take(&mut self) -> Vec<FeedSignal> {
        self.batches.pop_front().unwrap_or_default()
    }
}

/// A provider that records what it was asked.
#[derive(Default)]
pub struct FakeProvider {
    /// The actions, in order.
    pub sent: Vec<ProviderAction>,
}

impl Provider for FakeProvider {
    fn send(&mut self, action: ProviderAction) {
        self.sent.push(action);
    }
}

/// Every notification in [`style`], its width set by `width`; counts reloads.
pub struct FakeStyles {
    /// The cards' width.
    pub width: u32,
    /// How many times `reload` ran.
    pub reloads: usize,
}

impl Default for FakeStyles {
    fn default() -> Self {
        Self {
            width: 300,
            reloads: 0,
        }
    }
}

impl StyleSource for FakeStyles {
    fn style_for(&mut self, _: &NotificationView) -> CardStyle {
        CardStyle {
            width: self.width,
            ..style()
        }
    }

    fn reload(&mut self) {
        self.reloads += 1;
    }
}
