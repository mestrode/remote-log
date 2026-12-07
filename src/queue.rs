//! Bounded in-memory queue of log entries.

use crate::entry::Entry;
use crate::error::{Error, Result};
use crate::json;
use alloc::collections::VecDeque;
use alloc::string::String;

/// Fixed-capacity FIFO queue of [`Entry`] values.
pub struct EntryQueue {
    entries: VecDeque<Entry>,
    capacity: usize,
}

impl EntryQueue {
    /// New queue holding at most `capacity` entries.
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            capacity,
        }
    }

    /// Maximum number of buffered entries.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of buffered entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no entry is buffered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Enqueue an entry; `Err(Error::QueueFull)` when at capacity.
    pub fn push(&mut self, entry: Entry) -> Result<()> {
        if self.entries.len() >= self.capacity {
            return Err(Error::QueueFull);
        }
        self.entries.push_back(entry);
        Ok(())
    }

    /// Encode up to `max_bytes` bytes of NDJSON from the front of the queue.
    /// The first entry is always included, even if it alone exceeds
    /// `max_bytes`. Returns the encoded body and the number of entries it
    /// covers; the entries stay queued until [`EntryQueue::drop_front`].
    pub fn encode_batch(&self, max_bytes: usize) -> (String, usize) {
        let mut body = String::new();
        let mut count = 0usize;
        for entry in self.entries.iter() {
            let before = body.len();
            json::append_entry(&mut body, entry);
            count += 1;
            if body.len() > max_bytes && count > 1 {
                body.truncate(before);
                count -= 1;
                break;
            }
            if body.len() >= max_bytes {
                break;
            }
        }
        (body, count)
    }

    /// Remove the first `n` (already delivered) entries.
    pub fn drop_front(&mut self, n: usize) {
        for _ in 0..n {
            self.entries.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Level;
    use alloc::string::String;

    fn e(seq: u64) -> Entry {
        Entry {
            seq,
            timestamp_ms: None,
            level: Level::Info,
            target: String::from("t"),
            message: String::from("m"),
        }
    }

    #[test]
    fn push_respects_capacity() {
        let mut q = EntryQueue::new(2);
        assert!(q.push(e(1)).is_ok());
        assert!(q.push(e(2)).is_ok());
        assert_eq!(q.push(e(3)), Err(Error::QueueFull));
        assert_eq!(q.len(), 2);
    }

    #[test]
    fn batch_splits_on_byte_budget() {
        let mut q = EntryQueue::new(8);
        for seq in 1..=4 {
            q.push(e(seq)).unwrap();
        }
        let (body, count) = q.encode_batch(180);
        assert_eq!(count, 3);
        assert_eq!(body.lines().count(), 3);
        q.drop_front(count);
        assert_eq!(q.len(), 1);
        let (body, count) = q.encode_batch(1);
        assert_eq!(count, 1); // first entry is always included
        assert_eq!(body.lines().count(), 1);
    }
}
