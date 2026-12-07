//! # remote-log
//!
//! Remote logging client for embedded devices: buffers log entries in a
//! boundable queue and ships them as NDJSON batches to a configurable HTTP
//! server over any [`Transport`](transport::Transport).
//!
//! Embedded-first design:
//! - `no_std` + `alloc` core; the HTTP layer is a hand-rolled blocking
//!   HTTP/1.1 POST over any `embedded_io` connection.
//! - Nothing about the server is baked in: host, port, path and credentials
//!   live in [`ServerConfig`], supplied by the application at runtime.
//! - The queue is bounded; a full queue reports [`Error::QueueFull`] instead
//!   of silently dropping entries. Failed batches stay queued.
//!
//! ## Wire protocol
//!
//! One `POST {path}` per batch with `Content-Type: application/x-ndjson`;
//! the body is one JSON object per line:
//!
//! ```text
//! {"seq":1,"ts":1700000000000,"level":"info","target":"app","msg":"boot"}
//! ```
//!
//! `ts` is `null` when no time source is configured. Optional headers:
//! `Authorization: Bearer <token>` and `X-Device-Id: <id>`. Any `2xx`
//! status counts as delivered.
//!
//! ## Example (`no_std`, any `embedded_io` connection)
//!
//! ```no_run
//! use remote_log::{RemoteLogClient, ServerConfig, SimpleHttpTransport};
//!
//! struct TcpLikeStream;
//! #[derive(Debug)]
//! struct StreamError;
//! impl embedded_io::Error for StreamError {
//!     fn kind(&self) -> embedded_io::ErrorKind { embedded_io::ErrorKind::Other }
//! }
//! impl embedded_io::ErrorType for TcpLikeStream {
//!     type Error = StreamError;
//! }
//! impl embedded_io::Write for TcpLikeStream {
//!     fn write(&mut self, _: &[u8]) -> Result<usize, StreamError> { todo!() }
//!     fn flush(&mut self) -> Result<(), StreamError> { todo!() }
//! }
//! impl embedded_io::Read for TcpLikeStream {
//!     fn read(&mut self, _: &mut [u8]) -> Result<usize, StreamError> { todo!() }
//! }
//!
//! // `connect` opens a stream from YOUR network stack (TCP, TLS, ...):
//! fn connect(_server: &ServerConfig) -> remote_log::Result<TcpLikeStream> { todo!() }
//!
//! let transport = SimpleHttpTransport::new(connect);
//! let client = RemoteLogClient::new(ServerConfig::new("192.0.2.10", 80), transport);
//! ```
//!
//! On hosted targets (and ESP-IDF) enable the `std` feature and use
//! [`StdTcpTransport`]; the `log` feature adds [`RemoteLogger`], a
//! `log::Log` implementation. See the README for complete usage.

#![cfg_attr(not(feature = "std"), no_std)]
#![deny(missing_docs)]

extern crate alloc;

mod client;
mod config;
mod entry;
mod error;
mod json;
#[cfg(feature = "log")]
mod log_impl;
mod queue;
#[cfg(feature = "std")]
mod std_transport;
pub mod transport;

pub use crate::client::RemoteLogClient;
pub use crate::config::ServerConfig;
pub use crate::entry::{Entry, Level};
pub use crate::error::{Error, Result};
#[cfg(feature = "log")]
pub use crate::log_impl::RemoteLogger;
pub use crate::queue::EntryQueue;
#[cfg(feature = "std")]
pub use crate::std_transport::StdTcpTransport;
pub use crate::transport::{http_post, SimpleHttpTransport, Transport};
