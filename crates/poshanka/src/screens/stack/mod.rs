//! The stack: the notifications the provider shows, and where each card landed in the
//! last composed image, so a click or a tap finds its card. [`view_model`] turns it into
//! the cards to draw and [`view`] draws and composes them.
//!
//! ```text
//!   ┌──────────────────────────┐   top-right corner: the first notification on top,
//!   │ Summary                  │   narrower cards hugging the right edge
//!   │ body                     │
//!   └──────────────────────────┘
//!            gap
//!   ┌──────────────────────────┐
//!   │ Second                   │
//!   └──────────────────────────┘
//! ```

use poshanka_core::{NotificationState, NotificationView};
use poshanka_gui_ui::CardRow;
use poshanka_wayland::{Button, Corner, Event};

pub mod view;
pub mod view_model;

#[cfg(test)]
mod tests;

/// What a gesture asks of the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderAction {
    /// `close ID`: a left click on a card without actions.
    Close(u32),
    /// `activate ID`: a left click on a card with actions; the provider runs the
    /// `default` one.
    Activate(u32),
    /// `input ID KIND`: a right or middle click (`button_right`, `button_middle`) or a
    /// touch (`touch`); the provider decides.
    Input(u32, &'static str),
}

/// The stack's state.
#[derive(Debug)]
pub struct StackScreen {
    /// The corner the stack is anchored to.
    pub corner: Corner,
    /// Pixels between cards.
    pub gap: u32,
    notifications: NotificationState,
    /// Each card's extent in the last composed image.
    rows: Vec<CardRow>,
}

impl StackScreen {
    /// An empty stack at `corner`, `gap` pixels between cards.
    pub fn new(corner: Corner, gap: u32) -> Self {
        Self {
            corner,
            gap,
            notifications: NotificationState::default(),
            rows: Vec::new(),
        }
    }

    /// The notifications, in the provider's order.
    pub fn notifications(&self) -> &[NotificationView] {
        self.notifications.items()
    }

    /// Takes `items` as the notifications to show.
    pub fn replace(&mut self, items: Vec<NotificationView>) {
        self.notifications.replace(items);
    }

    /// Where each card landed in the image last shown (none when nothing is shown).
    pub fn laid_out(&mut self, rows: Vec<CardRow>) {
        self.rows = rows;
    }

    /// What a gesture on the shown image asks of the provider: nothing outside a card.
    pub fn gesture(&self, event: Event) -> Option<ProviderAction> {
        match event {
            Event::Click { button, x, y } => {
                let id = self.card_at(x, y)?;
                Some(match button {
                    // A whole-card shortcut: `activate` when the notification offers
                    // actions, otherwise `close`.
                    Button::Left if self.has_actions(id) => ProviderAction::Activate(id),
                    Button::Left => ProviderAction::Close(id),
                    Button::Right => ProviderAction::Input(id, "button_right"),
                    Button::Middle => ProviderAction::Input(id, "button_middle"),
                })
            }
            // Reported as a gesture: the provider decides what a touch does.
            Event::Touch { x, y } => Some(ProviderAction::Input(self.card_at(x, y)?, "touch")),
        }
    }

    fn has_actions(&self, id: u32) -> bool {
        self.notifications()
            .iter()
            .any(|item| item.id == id && item.has_actions)
    }

    /// The notification whose card contains `(x, y)`, in the image's pixels.
    fn card_at(&self, x: f64, y: f64) -> Option<u32> {
        if x < 0.0 || y < 0.0 {
            return None;
        }
        self.rows
            .iter()
            .find(|row| {
                x >= f64::from(row.x_start)
                    && x < f64::from(row.x_end)
                    && y >= f64::from(row.y_start)
                    && y < f64::from(row.y_end)
            })
            .map(|row| row.id)
    }
}
