mod command;
mod exec;
mod list;
mod provider;
mod state;

use serde::Deserialize;

use crate::model::{IconRef, NotificationView, RawIconData, Urgency};

pub use command::{CommandError, activate, close, input, run_command};
pub use exec::{fetch_list, spawn_feed_exec};
pub use provider::ProviderSpec;
pub use state::{FeedSignalKind, NotificationState};

/// Parsed NDJSON line from a provider feed script stdout (list response or subscribe event).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedMessage {
    /// A `list` reply: every notification.
    Items(Vec<NotificationView>),
    /// A subscription event.
    Event(FeedEvent),
}

/// Event pushed on a provider subscribe stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedEvent {
    /// The visible notifications changed.
    Update {
        /// Every visible notification, in order.
        items: Vec<NotificationView>,
    },
    /// The provider reloaded its config: styles may have changed.
    Reload,
    /// The provider's history changed (nothing to show).
    HistoryChanged,
}

/// Signal from the long-running provider feed stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedSignal {
    /// The notifications to show now.
    Items(Vec<NotificationView>),
    /// Styles may have changed: read the theme again.
    Reload,
}

/// Parse one NDJSON line from provider feed stdout.
pub fn parse_line(line: &str) -> Result<Option<FeedMessage>, ParseFeedError> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(None);
    }

    let raw: RawLine = serde_json::from_str(line).map_err(ParseFeedError::Json)?;

    match raw.msg_type.as_deref() {
        Some("items") => {
            let items = raw
                .items
                .unwrap_or_default()
                .into_iter()
                .map(NotificationView::try_from)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Some(FeedMessage::Items(items)))
        }
        Some("event") => {
            let event = raw
                .event
                .ok_or(ParseFeedError::MissingField { field: "event" })?;
            Ok(Some(FeedMessage::Event(event.try_into()?)))
        }
        // subscribe handshake and command replies are ignored by the feed parser.
        None => Ok(None),
        Some(other) => Err(ParseFeedError::UnknownType(other.to_string())),
    }
}

/// Why a feed line was not understood.
#[derive(Debug, thiserror::Error)]
pub enum ParseFeedError {
    /// Not JSON, or not the shape expected.
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// A field the message needs is missing.
    #[error("missing field `{field}`")]
    MissingField {
        /// Its name.
        field: &'static str,
    },
    /// A `type` other than `items` or `event`.
    #[error("unknown message type `{0}`")]
    UnknownType(String),
    /// An event `kind` poshanka doesn't know.
    #[error("unknown event kind `{0}`")]
    UnknownEventKind(String),
    /// An urgency other than `low`, `normal`, `critical`.
    #[error("unknown urgency `{0}`")]
    UnknownUrgency(String),
    /// The provider answered with an error.
    #[error("provider error: {0}")]
    Provider(String),
}

#[derive(Debug, Deserialize)]
struct RawLine {
    #[serde(rename = "type")]
    msg_type: Option<String>,
    #[serde(default)]
    items: Option<Vec<RawNotification>>,
    event: Option<RawEvent>,
}

#[derive(Debug, Deserialize)]
struct RawEvent {
    kind: String,
    #[serde(default)]
    items: Vec<RawNotification>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawNotification {
    id: u32,
    app_id: String,
    summary: String,
    #[serde(default)]
    body: String,
    urgency: String,
    timeout_ms: Option<i32>,
    #[serde(default)]
    has_actions: bool,
    #[serde(default)]
    icon: Option<RawIcon>,
    #[serde(default)]
    value: Option<i32>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    desktop_entry: Option<String>,
    #[serde(default)]
    body_markup: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawIcon {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    width: Option<i32>,
    #[serde(default)]
    height: Option<i32>,
    #[serde(default)]
    rowstride: Option<i32>,
    #[serde(default)]
    has_alpha: Option<bool>,
    #[serde(default)]
    bits_per_sample: Option<i32>,
    #[serde(default)]
    channels: Option<i32>,
    #[serde(default)]
    data: Option<String>,
}

impl From<RawIcon> for IconRef {
    fn from(raw: RawIcon) -> Self {
        let raw_data = match (
            raw.width,
            raw.height,
            raw.rowstride,
            raw.has_alpha,
            raw.bits_per_sample,
            raw.channels,
            raw.data,
        ) {
            (
                Some(width),
                Some(height),
                Some(rowstride),
                Some(has_alpha),
                Some(bits_per_sample),
                Some(channels),
                Some(data_base64),
            ) => Some(RawIconData {
                width,
                height,
                rowstride,
                has_alpha,
                bits_per_sample,
                channels,
                data_base64,
            }),
            _ => None,
        };
        Self {
            name: raw.name,
            path: raw.path,
            raw: raw_data,
        }
    }
}

impl TryFrom<RawEvent> for FeedEvent {
    type Error = ParseFeedError;

    fn try_from(raw: RawEvent) -> Result<Self, Self::Error> {
        match raw.kind.as_str() {
            "update" => {
                let items = raw
                    .items
                    .into_iter()
                    .map(NotificationView::try_from)
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Self::Update { items })
            }
            "reload" => Ok(Self::Reload),
            "history_changed" => Ok(Self::HistoryChanged),
            other => Err(ParseFeedError::UnknownEventKind(other.to_string())),
        }
    }
}

impl TryFrom<RawNotification> for NotificationView {
    type Error = ParseFeedError;

    fn try_from(raw: RawNotification) -> Result<Self, Self::Error> {
        Ok(Self {
            id: raw.id,
            app_id: raw.app_id,
            summary: raw.summary,
            body: raw.body,
            urgency: parse_urgency(&raw.urgency)?,
            timeout_ms: raw.timeout_ms,
            has_actions: raw.has_actions,
            icon: raw.icon.map(IconRef::from),
            progress: raw.value,
            category: raw.category,
            desktop_entry: raw.desktop_entry,
            body_markup: raw.body_markup,
        })
    }
}

fn parse_urgency(raw: &str) -> Result<Urgency, ParseFeedError> {
    match raw {
        "low" => Ok(Urgency::Low),
        "normal" => Ok(Urgency::Normal),
        "critical" => Ok(Urgency::Critical),
        other => Err(ParseFeedError::UnknownUrgency(other.to_string())),
    }
}

/// Reads everything waiting on the feed's wakeup socket, so polling it blocks again.
pub fn drain_wakeup(stream: &mut std::os::unix::net::UnixStream) {
    use std::io::Read;
    let mut buf = [0u8; 64];
    loop {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

#[cfg(test)]
mod tests;
