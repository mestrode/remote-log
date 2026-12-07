//! Log entries and severity levels.

use alloc::string::String;

/// Severity of a log entry, mirroring the usual five log levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Very verbose tracing output.
    Trace,
    /// Debugging output.
    Debug,
    /// Informational messages.
    Info,
    /// Recoverable problems.
    Warn,
    /// Failures that need attention.
    Error,
}

impl Level {
    /// Lowercase wire representation used in the NDJSON body.
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Trace => "trace",
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }
}

/// A single queued log entry.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Monotonic per-client sequence number (starts at 1).
    pub seq: u64,
    /// Device timestamp in ms since the Unix epoch, if a time source is
    /// configured.
    pub timestamp_ms: Option<u64>,
    /// Severity level.
    pub level: Level,
    /// Origin of the message, e.g. a module path.
    pub target: String,
    /// The log message itself.
    pub message: String,
}
