pub mod exit_code;
pub mod global;
pub mod pid;
pub mod process;
pub mod scope;
pub mod table;

// Re-export key types at crate root for ergonomic imports.
pub use exit_code::ExitCode;
pub use global::{init_process_table, process_table, reset_process_table_for_testing};
pub use pid::{Pid, PidAllocator};
pub use process::{ProcessEntry, ProcessKind, ProcessState};
pub use scope::{ExecutionScope, scope_for_command};
pub use table::{ProcessTable, SharedProcessTable};
