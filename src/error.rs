//! Error type shared across the crate.

use core::fmt;

/// Errors produced while queueing or transmitting log entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The entry queue is full; the entry was not accepted. Flush the
    /// client to free capacity.
    QueueFull,
    /// The transport failed to deliver the batch (connection refused or
    /// broken, write error, malformed response, ...). Queued entries are
    /// kept for the next flush.
    Transport,
    /// The configured endpoint requires TLS, which the selected transport
    /// does not support. Use a TLS-capable [`crate::Transport`].
    TlsUnsupported,
    /// The server answered with a non-2xx HTTP status code.
    Status(u16),
}

/// Result type used across this crate.
pub type Result<T> = core::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::QueueFull => write!(f, "log queue is full"),
            Error::Transport => write!(f, "transport failed"),
            Error::TlsUnsupported => write!(f, "TLS is not supported by this transport"),
            Error::Status(code) => write!(f, "server returned HTTP status {code}"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for Error {}
