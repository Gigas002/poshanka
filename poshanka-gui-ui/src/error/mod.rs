//! Why a card could not be drawn.

use thiserror::Error;

/// Why a card could not be measured or painted.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("render error: {0}")]
pub struct RenderError(pub String);

#[cfg(test)]
mod tests;
