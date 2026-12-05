use crate::model::NotificationView;

use super::FeedSignal;

/// In-memory snapshot of visible notifications from the provider feed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationState {
    items: Vec<NotificationView>,
}

impl NotificationState {
    /// The notifications, in the provider's order.
    pub fn items(&self) -> &[NotificationView] {
        &self.items
    }

    /// How many.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Takes `items` as the new snapshot.
    pub fn replace(&mut self, items: Vec<NotificationView>) {
        self.items = items;
    }

    /// Applies a feed signal; says which kind it was.
    pub fn apply_signal(&mut self, signal: FeedSignal) -> FeedSignalKind {
        match signal {
            FeedSignal::Items(items) => {
                self.replace(items);
                FeedSignalKind::Items
            }
            FeedSignal::Reload => FeedSignalKind::Reload,
        }
    }
}

#[cfg(test)]
mod tests;

/// Which kind of [`FeedSignal`] was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedSignalKind {
    /// New notifications.
    Items,
    /// A reload.
    Reload,
}
