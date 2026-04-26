use std::time::Instant;

use crate::exit_code::ExitCode;
use crate::pid::Pid;

/// Process state per the R/S/T/Z/P model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessState {
    Running,   // R
    Sleeping,  // S (defined, not used in Phase 2)
    Suspended, // T (defined, not used in Phase 2)
    Zombie,    // Z
    Pending,   // P (defined, not used in Phase 2)
}

impl ProcessState {
    /// Return the single-character representation of this state.
    pub fn as_char(&self) -> char {
        match self {
            Self::Running => 'R',
            Self::Sleeping => 'S',
            Self::Suspended => 'T',
            Self::Zombie => 'Z',
            Self::Pending => 'P',
        }
    }
}

/// The kind of process, determining dispatch behavior.
///
/// Note: There is no explicit `start()` method. Inserting a ProcessEntry with
/// state=Running into the ProcessTable IS the start operation. The synthetic
/// process model does not spawn OS processes.
#[derive(Debug, Clone)]
pub enum ProcessKind {
    /// A shell builtin command.
    Builtin { name: String },
    /// An external command.
    External { path: String },
    /// A pipeline of child processes.
    Pipeline { children: Vec<Pid> },
    /// The shell itself (PID 1).
    Shell,
}

impl ProcessKind {
    /// Return the current state of the process. In the synthetic model,
    /// state is stored on the ProcessEntry, so this just returns it.
    pub fn status(&self, entry: &ProcessEntry) -> ProcessState {
        entry.state
    }

    /// Wait for the process to complete. In Phase 2, all processes complete
    /// synchronously (builtins and shell), so this is a no-op.
    pub async fn wait(&self) {
        // Synthetic processes complete synchronously in Phase 2.
        // This becomes meaningful when background jobs are added in Phase 9.
    }

    /// Kill the process by transitioning it to Zombie with Interrupted exit code.
    #[deprecated(note = "use ProcessTable::kill() instead")]
    pub fn kill(&self, table: &mut crate::table::ProcessTable, pid: Pid) {
        table.kill(pid);
    }
}

/// An entry in the process table representing a single process.
#[derive(Debug, Clone)]
pub struct ProcessEntry {
    pub pid: Pid,
    pub ppid: Pid,
    pub state: ProcessState,
    pub command: String,
    pub start_time: Instant,
    pub exit_code: Option<ExitCode>,
    pub kind: ProcessKind,
}
