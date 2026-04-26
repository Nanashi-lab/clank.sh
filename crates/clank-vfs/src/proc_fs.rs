use std::time::Instant;

use clank_process::{ProcessEntry, ProcessKind, ProcessState, ProcessTable};

use crate::vfs::DirEntry;

/// Format the start time of a process relative to VFS initialization.
///
/// Since `Instant` has no wall-clock meaning, we compute the elapsed duration
/// since the process started and display it as a relative time string.
fn format_elapsed(start_time: Instant) -> String {
    let elapsed = start_time.elapsed();
    let secs = elapsed.as_secs();
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{hours}:{mins:02}:{s:02}")
}

/// Extract the first token (command name) from a command string.
fn first_token(command: &str) -> &str {
    command.split_whitespace().next().unwrap_or(command)
}

/// Return the human-readable name for a process state.
fn state_name(state: ProcessState) -> &'static str {
    match state {
        ProcessState::Running => "running",
        ProcessState::Sleeping => "sleeping",
        ProcessState::Suspended => "stopped",
        ProcessState::Zombie => "zombie",
        ProcessState::Pending => "pending",
    }
}

/// Return a description of the process kind.
fn kind_name(kind: &ProcessKind) -> String {
    match kind {
        ProcessKind::Builtin { name } => format!("builtin({name})"),
        ProcessKind::External { path } => format!("external({path})"),
        ProcessKind::Pipeline { children } => {
            let pids: Vec<String> = children.iter().map(|p| p.to_string()).collect();
            format!("pipeline({})", pids.join(","))
        }
        ProcessKind::Shell => "shell".to_string(),
    }
}

/// Return the execution scope name for a process kind.
fn scope_name(kind: &ProcessKind) -> &'static str {
    match kind {
        ProcessKind::Shell => "shell",
        ProcessKind::Builtin { .. } => "builtin",
        ProcessKind::External { .. } => "subprocess",
        ProcessKind::Pipeline { .. } => "subprocess",
    }
}

/// Generate Linux-like `/proc/<pid>/status` content from a process entry.
///
/// Format:
/// ```text
/// Name:     <command-name>
/// State:    <state> (<char>)
/// Pid:      <pid>
/// PPid:     <ppid>
/// ExitCode: <code or ->
/// StartTime: <elapsed>
/// Kind:     <kind>
/// Scope:    <scope>
/// ```
pub fn generate_proc_status(entry: &ProcessEntry) -> String {
    let exit = entry
        .exit_code
        .map_or("-".to_string(), |c| format!("{}", u8::from(c)));

    format!(
        "Name:\t{name}\n\
         State:\t{state} ({state_char})\n\
         Pid:\t{pid}\n\
         PPid:\t{ppid}\n\
         ExitCode:\t{exit}\n\
         StartTime:\t{start}\n\
         Kind:\t{kind}\n\
         Scope:\t{scope}\n",
        name = first_token(&entry.command),
        state = state_name(entry.state),
        state_char = entry.state.as_char(),
        pid = entry.pid,
        ppid = entry.ppid,
        exit = exit,
        start = format_elapsed(entry.start_time),
        kind = kind_name(&entry.kind),
        scope = scope_name(&entry.kind),
    )
}

/// Generate `/proc/<pid>/cmdline` content: null-byte separated args.
pub fn generate_proc_cmdline(entry: &ProcessEntry) -> Vec<u8> {
    let args: Vec<&str> = entry.command.split_whitespace().collect();
    let mut result = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        if i > 0 {
            result.push(0u8);
        }
        result.extend_from_slice(arg.as_bytes());
    }
    result
}

/// Generate `/proc/<pid>/environ` content: null-byte separated KEY=VALUE pairs.
///
/// In the synthetic model, all processes share the shell's environment.
/// The caller provides the current environment snapshot.
pub fn generate_proc_environ(env: &[(String, String)]) -> Vec<u8> {
    let mut result = Vec::new();
    for (i, (key, value)) in env.iter().enumerate() {
        if i > 0 {
            result.push(0u8);
        }
        result.extend_from_slice(format!("{key}={value}").as_bytes());
    }
    result
}

/// Generate `/proc/clank/system-prompt` content.
///
/// Returns the full AI-ready system prompt with:
/// 1. AI identity and instructions (from clank_ai::prompt)
/// 2. Human-readable tool listing (name + description)
/// 3. VFS layout reference (useful for human readers)
///
/// Acquires ManifestRegistry read lock, releases it before other operations
/// per lock ordering rules.
pub fn generate_system_prompt(process_count: usize) -> String {
    // Step 1: Acquire ManifestRegistry (read lock, release before other locks)
    let tools = if let Some(reg) = clank_manifest::try_registry() {
        let guard = reg.read().unwrap_or_else(|p| p.into_inner());
        clank_ai::generate_tool_definitions(&guard)
    } else {
        // No registry available yet -- generate with execute fallback only
        clank_ai::generate_tool_definitions(&clank_manifest::ManifestRegistry::new())
    };
    // guard is dropped here (lock released)

    // Step 2: Generate the AI identity/instructions prompt
    let ai_prompt = clank_ai::prompt::generate_system_prompt(&tools);

    // Step 3: Build human-readable tool summary
    let mut tool_listing = String::from("Available tools:\n");
    for tool in &tools {
        tool_listing.push_str(&format!("  {} - {}\n", tool.name, tool.description));
    }

    // Step 4: VFS layout section (kept for human readers of /proc/clank/system-prompt)
    let vfs_layout = "VFS Layout:\n\
         /bin/     - virtual read-only namespace for builtins\n\
         /dev/     - device nodes (null, stdin, stdout, stderr)\n\
         /etc/     - configuration (reserved)\n\
         /home/    - user home directory (passthrough)\n\
         /mnt/     - mount points (reserved)\n\
         /proc/    - process information\n\
         /tmp/     - temporary files (passthrough)\n\
         /usr/     - user programs and libraries\n\
         /var/     - variable data and logs\n"
        .to_string();

    format!(
        "clank shell v{version}\n\
         \n\
         {ai_prompt}\n\
         \n\
         Processes: {process_count}\n\
         \n\
         {tool_listing}\n\
         {vfs_layout}",
        version = env!("CARGO_PKG_VERSION"),
    )
}

/// Generate directory entries for `/proc/` root.
///
/// Returns numeric PID directories for each process plus `clank` and `self`.
pub fn proc_root_entries(table: &ProcessTable) -> Vec<DirEntry> {
    let mut entries: Vec<DirEntry> = table
        .list()
        .map(|entry| DirEntry {
            name: entry.pid.to_string(),
            is_dir: true,
        })
        .collect();

    // Sort numeric PIDs
    entries.sort_by(|a, b| {
        let a_num: u32 = a.name.parse().unwrap_or(u32::MAX);
        let b_num: u32 = b.name.parse().unwrap_or(u32::MAX);
        a_num.cmp(&b_num)
    });

    // Add static entries
    entries.push(DirEntry {
        name: "clank".to_string(),
        is_dir: true,
    });
    entries.push(DirEntry {
        name: "self".to_string(),
        is_dir: true,
    });

    entries
}

/// Generate directory entries for `/proc/<pid>/`.
///
/// Fixed set: cmdline, environ, status.
pub fn proc_pid_entries() -> Vec<DirEntry> {
    vec![
        DirEntry {
            name: "cmdline".to_string(),
            is_dir: false,
        },
        DirEntry {
            name: "environ".to_string(),
            is_dir: false,
        },
        DirEntry {
            name: "status".to_string(),
            is_dir: false,
        },
    ]
}
