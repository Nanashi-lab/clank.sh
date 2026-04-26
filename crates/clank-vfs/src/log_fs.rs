use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// A structured log event stored in the ring buffer.
///
/// All events include timestamp, PID, PPID, event type, and payload.
/// Serialized as a single JSON object per line (JSONL format).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LogEvent {
    /// ISO 8601 timestamp.
    pub ts: String,
    /// Process ID that generated the event.
    pub pid: u32,
    /// Parent process ID.
    pub ppid: u32,
    /// Event type (e.g., "exec", "exit", "vfs_access").
    pub event: String,
    /// Event-specific payload.
    pub payload: serde_json::Value,
}

/// In-memory ring buffer for log events.
///
/// When the buffer reaches max capacity, the oldest event is evicted
/// on each new push. Events are stored in insertion order.
#[derive(Debug)]
pub struct LogBuffer {
    events: VecDeque<LogEvent>,
    max_size: usize,
}

impl LogBuffer {
    /// Create a new log buffer with the given maximum capacity.
    pub fn new(max_size: usize) -> Self {
        Self {
            events: VecDeque::with_capacity(max_size.min(1024)),
            max_size,
        }
    }

    /// Push an event into the buffer, evicting the oldest if at capacity.
    pub fn push(&mut self, event: LogEvent) {
        if self.events.len() >= self.max_size {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    /// Generate JSONL output (one JSON object per line).
    pub fn to_jsonl(&self) -> String {
        self.events
            .iter()
            .map(|e| serde_json::to_string(e).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Return the number of events in the buffer.
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Return true if the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}
