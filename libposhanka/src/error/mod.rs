use std::path::PathBuf;

use thiserror::Error;

/// Why running the stack failed.
#[derive(Debug, Error)]
pub enum PoshankaError {
    /// A file or socket at `path` failed.
    #[error("failed to read {path}: {source}")]
    Io {
        /// The file, or what the descriptor was for.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },

    /// No compositor to connect to.
    #[error("failed to connect to Wayland compositor: {0}")]
    WaylandConnect(#[from] wayland_client::ConnectError),

    /// The connection failed or the compositor sent an error.
    #[error("Wayland protocol error: {0}")]
    WaylandProtocol(String),

    /// A card could not be drawn.
    #[error("render error: {0}")]
    Render(String),
}

#[cfg(test)]
mod tests;
