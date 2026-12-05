//! Why the overlay failed.

use std::path::PathBuf;

use thiserror::Error;

/// Why the overlay could not be shown or kept up.
#[derive(Debug, Error)]
pub enum OverlayError {
    /// A buffer's backing file at `path` failed.
    #[error("failed to read {path}: {source}")]
    Io {
        /// Where.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// No compositor to connect to.
    #[error("failed to connect to Wayland compositor: {0}")]
    Connect(#[from] wayland_client::ConnectError),
    /// The connection failed or the compositor sent an error.
    #[error("Wayland protocol error: {0}")]
    Protocol(String),
}

#[cfg(test)]
mod tests;
