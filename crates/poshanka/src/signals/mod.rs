//! `SIGTERM`/`SIGINT` as a readable file descriptor, so the Wayland loop can
//! poll for them and stop cleanly.
//!
//! signal-hook's handler writes a byte to a socket pair (the self-pipe trick).
//! Unlike blocking the signals for a `signalfd`, this leaves the signal mask
//! alone, which child processes would inherit; handlers are reset to the
//! default by `exec`, so children such as the feed script still die on
//! `SIGTERM`.

use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::low_level::pipe;

/// Install handlers for `SIGTERM` and `SIGINT` and return a descriptor that
/// becomes readable when one arrives; `None` (default handling kept) if that
/// fails.
pub fn stop_signals() -> Option<OwnedFd> {
    let (read, write) = UnixStream::pair().ok()?;
    read.set_nonblocking(true).ok()?;
    // The handler sends without blocking: a full socket (a stop already
    // pending) loses nothing.
    pipe::register(SIGTERM, write.try_clone().ok()?).ok()?;
    pipe::register(SIGINT, write).ok()?;
    Some(read.into())
}

#[cfg(test)]
mod tests;
