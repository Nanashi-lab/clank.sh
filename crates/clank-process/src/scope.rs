/// Execution scope determines how a command interacts with the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionScope {
    /// Command mutates parent shell state (cd, export, source, etc.)
    ParentShell,
    /// Shell-internal command (none in Phase 2)
    ShellInternal,
    /// Command runs as a subprocess (default for external commands)
    Subprocess,
}

/// Look up the execution scope for a command by name.
///
/// Parent-shell commands: cd, export, source, ., unset, exec, exit
/// Everything else defaults to Subprocess.
/// No ShellInternal commands in Phase 2.
pub fn scope_for_command(name: &str) -> ExecutionScope {
    match name {
        "cd" | "export" | "source" | "." | "unset" | "exec" | "exit" => ExecutionScope::ParentShell,
        _ => ExecutionScope::Subprocess,
    }
}
