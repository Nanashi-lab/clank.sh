use std::collections::BTreeMap;
use std::path::PathBuf;

/// A node in the virtual filesystem tree.
///
/// Uses enum dispatch (not trait objects) to avoid vtable overhead
/// and lifetime complexity. The set of node types is closed.
#[derive(Debug)]
pub enum VfsNode {
    /// Static directory with fixed children (e.g., /bin/, /usr/).
    StaticDir { children: BTreeMap<String, VfsNode> },
    /// Directory whose children are generated dynamically (e.g., /proc/).
    DynamicDir { generator: DirGenerator },
    /// File with content computed on read (e.g., /proc/<pid>/status).
    ComputedFile { generator: FileGenerator },
    /// /dev/null: discards writes, returns empty on read.
    DevNull,
    /// /dev/stdin: maps to shell's stdin.
    DevStdin,
    /// /dev/stdout: maps to shell's stdout.
    DevStdout,
    /// /dev/stderr: maps to shell's stderr.
    DevStderr,
    /// Pass-through to real filesystem (e.g., /home/, /tmp/).
    Passthrough { real_path: PathBuf },
    /// Log buffer reader (e.g., /var/log/shell.log).
    LogFile { buffer_name: String },
    /// Symlink to another VFS path.
    Symlink { target: String },
}

/// Generator for dynamic directory children.
#[derive(Debug, Clone)]
pub enum DirGenerator {
    /// Lists PIDs from process table + static entries (clank/, self).
    ProcRoot,
    /// Lists files for a specific PID: status, cmdline, environ.
    ProcPid(u32),
    /// Lists /proc/clank/ contents: system-prompt.
    ProcClank,
    /// Lists registered builtin command names from ManifestRegistry.
    BinCommands,
}

/// Generator for computed file content.
#[derive(Debug, Clone)]
pub enum FileGenerator {
    /// /proc/<pid>/status
    ProcStatus(u32),
    /// /proc/<pid>/cmdline
    ProcCmdline(u32),
    /// /proc/<pid>/environ
    ProcEnviron(u32),
    /// /proc/clank/system-prompt
    SystemPrompt,
    /// /bin/<command> -- returns help text for a registered builtin
    BinCommand(String),
}
