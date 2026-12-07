//! The logging client: queueing, batching, flushing.

use crate::config::ServerConfig;
use crate::entry::{Entry, Level};
use crate::error::Result;
use crate::queue::EntryQueue;
use crate::transport::Transport;
use alloc::string::String;

/// Default queue capacity (entries).
pub const DEFAULT_QUEUE_CAPACITY: usize = 256;
/// Default auto-flush threshold (entries).
pub const DEFAULT_FLUSH_THRESHOLD: usize = 32;
/// Default maximum NDJSON body size per HTTP request (bytes).
pub const DEFAULT_MAX_BODY_BYTES: usize = 4096;

/// Remote logging client.
///
/// Buffers entries in a bounded queue and flushes them as NDJSON batches
/// through a [`Transport`], either explicitly via [`RemoteLogClient::flush`]
/// or automatically once `flush_threshold` entries are queued.
///
/// Entries survive failed transports: a failed flush keeps the batch queued.
pub struct RemoteLogClient<T> {
    server: ServerConfig,
    /// Delivered through this transport. Exposed for tests in other modules.
    pub(crate) transport: T,
    queue: EntryQueue,
    next_seq: u64,
    now_ms: Option<fn() -> u64>,
    flush_threshold: usize,
    max_body_bytes: usize,
}

impl<T: Transport> RemoteLogClient<T> {
    /// New client for `server`, delivering through `transport`.
    pub fn new(server: ServerConfig, transport: T) -> Self {
        Self {
            server,
            transport,
            queue: EntryQueue::new(DEFAULT_QUEUE_CAPACITY),
            next_seq: 1,
            now_ms: None,
            flush_threshold: DEFAULT_FLUSH_THRESHOLD,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
        }
    }

    /// Queue capacity (max buffered entries). Default 256.
    pub fn with_queue_capacity(mut self, capacity: usize) -> Self {
        self.queue = EntryQueue::new(capacity);
        self
    }

    /// Auto-flush once this many entries are queued. Default 32;
    /// `0` disables auto-flush.
    pub fn with_flush_threshold(mut self, threshold: usize) -> Self {
        self.flush_threshold = threshold;
        self
    }

    /// Maximum NDJSON body bytes per HTTP request. Default 4096.
    pub fn with_max_body_bytes(mut self, max_bytes: usize) -> Self {
        self.max_body_bytes = max_bytes;
        self
    }

    /// Register a wall-clock source (ms since epoch) stamped into each entry.
    pub fn with_timestamp(mut self, now_ms: fn() -> u64) -> Self {
        self.now_ms = Some(now_ms);
        self
    }

    /// Queue one entry. Auto-flushes when the flush threshold is reached.
    ///
    /// Returns `Err(Error::QueueFull)` when the queue is full; the entry is
    /// dropped in that case (oldest entries are never silently discarded).
    /// A failing auto-flush is returned as `Err`, but the entry stays
    /// queued for a later [`RemoteLogClient::flush`].
    pub fn log(&mut self, level: Level, target: &str, message: &str) -> Result<()> {
        let entry = Entry {
            seq: self.next_seq,
            timestamp_ms: self.now_ms.map(|f| f()),
            level,
            target: String::from(target),
            message: String::from(message),
        };
        self.next_seq = self.next_seq.wrapping_add(1);
        self.queue.push(entry)?;
        if self.flush_threshold != 0 && self.queue.len() >= self.flush_threshold {
            self.flush()?;
        }
        Ok(())
    }

    /// Flush all queued entries in batches through the transport.
    ///
    /// Returns the number of entries delivered. Queued entries survive a
    /// failed flush.
    pub fn flush(&mut self) -> Result<usize> {
        let mut delivered = 0usize;
        while !self.queue.is_empty() {
            let (body, count) = self.queue.encode_batch(self.max_body_bytes);
            if count == 0 {
                break;
            }
            self.transport.send_batch(&self.server, body.as_bytes())?;
            self.queue.drop_front(count);
            delivered += count;
        }
        Ok(delivered)
    }

    /// Number of entries currently queued (not yet delivered).
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Active server configuration.
    pub fn server(&self) -> &ServerConfig {
        &self.server
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use alloc::string::String;
    use alloc::vec::Vec;

    #[derive(Default)]
    struct MockTransport {
        bodies: Vec<String>,
        fail: bool,
    }

    impl Transport for MockTransport {
        fn send_batch(&mut self, _server: &ServerConfig, body: &[u8]) -> Result<()> {
            if self.fail {
                return Err(Error::Transport);
            }
            self.bodies.push(String::from_utf8_lossy(body).into_owned());
            Ok(())
        }
    }

    fn client() -> RemoteLogClient<MockTransport> {
        RemoteLogClient::new(
            ServerConfig::new("192.0.2.10", 8080),
            MockTransport::default(),
        )
        .with_flush_threshold(2)
    }

    #[test]
    fn queues_and_auto_flushes() {
        let mut c = client();
        c.log(Level::Info, "app", "one").unwrap();
        assert_eq!(c.queued(), 1); // below threshold, still queued
        c.log(Level::Warn, "app", "two").unwrap();
        assert_eq!(c.queued(), 0); // threshold reached, flushed
        assert_eq!(c.transport.bodies.len(), 1);
        assert!(c.transport.bodies[0].contains("\"msg\":\"one\""));
        assert!(c.transport.bodies[0].contains("\"msg\":\"two\""));
        assert_eq!(c.transport.bodies[0].lines().count(), 2);
    }

    #[test]
    fn failed_flush_keeps_entries() {
        let mut c = client().with_flush_threshold(0);
        c.transport.fail = true;
        c.log(Level::Error, "app", "boom").unwrap();
        assert_eq!(c.flush(), Err(Error::Transport));
        assert_eq!(c.queued(), 1);
        c.transport.fail = false;
        assert_eq!(c.flush().unwrap(), 1);
        assert_eq!(c.queued(), 0);
    }

    #[test]
    fn queue_full_is_reported() {
        let mut c = client().with_queue_capacity(1).with_flush_threshold(0);
        c.log(Level::Info, "a", "1").unwrap();
        assert_eq!(c.log(Level::Info, "a", "2"), Err(Error::QueueFull));
    }

    #[test]
    fn sequence_numbers_are_monotonic() {
        let mut c = client().with_flush_threshold(0);
        c.log(Level::Info, "a", "1").unwrap();
        c.log(Level::Info, "a", "2").unwrap();
        c.flush().unwrap();
        let body = &c.transport.bodies[0];
        assert!(body.contains("\"seq\":1"));
        assert!(body.contains("\"seq\":2"));
    }

    #[test]
    fn timestamp_source_is_used() {
        fn now() -> u64 {
            1700000000000
        }
        let mut c = client().with_flush_threshold(0).with_timestamp(now);
        c.log(Level::Info, "a", "1").unwrap();
        c.flush().unwrap();
        assert!(c.transport.bodies[0].contains("\"ts\":1700000000000"));
    }
}
