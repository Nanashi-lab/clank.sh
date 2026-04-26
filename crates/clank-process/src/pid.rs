use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

/// A unique process identifier. PID 1 is reserved for the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pid(pub u32);

impl fmt::Display for Pid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Allocates monotonically increasing PIDs starting at 2.
/// PID 1 is reserved for the shell and must be created manually.
pub struct PidAllocator {
    next: AtomicU32,
}

impl PidAllocator {
    pub fn new() -> Self {
        Self {
            next: AtomicU32::new(2),
        }
    }

    /// Allocate the next PID. Thread-safe via atomic fetch_add.
    pub fn allocate(&self) -> Pid {
        Pid(self.next.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for PidAllocator {
    fn default() -> Self {
        Self::new()
    }
}
