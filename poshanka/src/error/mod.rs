use std::path::PathBuf;

use thiserror::Error;

/// Why the config or theme could not be used, or the stack stopped.
#[derive(Debug, Error)]
pub enum Error {
    /// A file at `path` could not be read.
    #[error("failed to read {path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },

    /// `config.toml` is wrong.
    #[error("invalid config: {0}")]
    Config(String),

    /// The theme or an override fragment is wrong.
    #[error("invalid theme: {0}")]
    Theme(String),

    /// The overlay failed.
    #[error(transparent)]
    Overlay(#[from] poshanka_wayland::OverlayError),

    /// A color isn't `#RRGGBB[AA]`.
    #[error("invalid color: {0}")]
    InvalidHexRgba(#[from] poshanka_gui_ui::ParseHexRgbaError),
}

#[cfg(test)]
mod tests;
