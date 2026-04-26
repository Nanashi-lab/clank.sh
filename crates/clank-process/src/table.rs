use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use crate::exit_code::ExitCode;
use crate::pid::{Pid, PidAllocator};
use crate::process::{ProcessEntry, ProcessKind, ProcessState};

/// Maximum number of zombie processes before oldest-first eviction.
const MAX_ZOMBIES: usize = 1024;

/// Shared, async-safe process table. Use `Arc<tokio::sync::RwLock<ProcessTable>>`
/// so multiple readers can access while a single writer mutates.
///
/// CRITICAL: Never hold this lock across await points. The table methods are
/// synchronous (called within a lock guard scope).
pub type SharedProcessTable = Arc<tokio::sync::RwLock<ProcessTable>>;

/// The process table stores all active and zombie process entries.
pub struct ProcessTable {
    entries: HashMap<Pid, ProcessEntry>,
    allocator: PidAllocator,
    /// Tracks zombie PIDs in insertion order for oldest-first eviction.
    zombie_order: VecDeque<Pid>,
}

impl ProcessTable {
    /// Create a new process table with PID 1 (shell) pre-inserted.
    pub fn new() -> Self {
        let mut entries = HashMap::new();
        entries.insert(
            Pid(1),
            ProcessEntry {
                pid: Pid(1),
                ppid: Pid(0), // shell has no parent
                state: ProcessState::Running,
                command: "clank".to_string(),
                start_time: Instant::now(),
                exit_code: None,
                kind: ProcessKind::Shell,
            },
        );

        Self {
            entries,
            allocator: PidAllocator::new(),
            zombie_order: VecDeque::new(),
        }
    }

    /// Allocate the next PID from the monotonic allocator.
    pub fn allocate_pid(&self) -> Pid {
        self.allocator.allocate()
    }

    /// Insert a process entry into the table.
    pub fn insert(&mut self, entry: ProcessEntry) {
        self.entries.insert(entry.pid, entry);
    }

    /// Look up a process by PID.
    pub fn get(&self, pid: Pid) -> Option<&ProcessEntry> {
        self.entries.get(&pid)
    }

    /// Look up a process by PID (mutable).
    pub fn get_mut(&mut self, pid: Pid) -> Option<&mut ProcessEntry> {
        self.entries.get_mut(&pid)
    }

    /// Transition a process to Zombie state with the given exit code.
    /// Returns `true` if the process was found and transitioned, `false` if PID not found
    /// or already in Zombie state.
    pub fn transition_to_zombie(&mut self, pid: Pid, exit_code: ExitCode) -> bool {
        if let Some(entry) = self.entries.get_mut(&pid) {
            if entry.state == ProcessState::Zombie {
                return false; // Already zombie, avoid duplicate in zombie_order
            }
            entry.state = ProcessState::Zombie;
            entry.exit_code = Some(exit_code);
            self.zombie_order.push_back(pid);
            self.evict_if_needed();
            true
        } else {
            false
        }
    }

    /// Reap a zombie process: return its exit code and remove it from the table.
    /// Returns None if the process is not in Zombie state or does not exist.
    pub fn reap(&mut self, pid: Pid) -> Option<ExitCode> {
        if let Some(entry) = self.entries.get(&pid)
            && entry.state == ProcessState::Zombie
        {
            let code = entry.exit_code;
            self.entries.remove(&pid);
            if let Some(pos) = self.zombie_order.iter().position(|p| *p == pid) {
                self.zombie_order.remove(pos);
            }
            return code;
        }
        None
    }

    /// Kill a process by transitioning it to Zombie with Interrupted exit code.
    pub fn kill(&mut self, pid: Pid) {
        self.transition_to_zombie(pid, ExitCode::Interrupted);
    }

    /// List all process entries.
    pub fn list(&self) -> impl Iterator<Item = &ProcessEntry> {
        self.entries.values()
    }

    /// Evict oldest zombies if the count exceeds MAX_ZOMBIES.
    fn evict_if_needed(&mut self) {
        while self.zombie_order.len() > MAX_ZOMBIES {
            if let Some(oldest) = self.zombie_order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
    }
}

impl Default for ProcessTable {
    fn default() -> Self {
        Self::new()
    }
}
