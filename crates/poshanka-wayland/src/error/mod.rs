//! Why the overlay failed.

use thiserror::Error;

/// Why the overlay could not be shown or kept up.
#[derive(Debug, Error)]
pub enum OverlayError {
    /// The compositor lacks a global the overlay needs.
    #[error("the compositor lacks {global}: {reason}")]
    Missing {
        /// The global's interface.
        global: &'static str,
        /// Why binding it failed.
        reason: String,
    },

    /// A shared-memory buffer could not be made or shown.
    #[error("shared-memory buffer: {0}")]
    Shm(String),

    /// No compositor to connect to.
    #[error("failed to connect to Wayland compositor: {0}")]
    Connect(#[from] wayland_client::ConnectError),
    /// The connection failed or the compositor sent an error.
    #[error("Wayland protocol error: {0}")]
    Protocol(String),
}

#[cfg(test)]
mod tests;
