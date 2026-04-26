use std::sync::Once;
use std::time::Instant;

use clank_process::{
    Pid, ProcessEntry, ProcessKind, ProcessState, init_process_table, process_table,
    reset_process_table_for_testing,
};
use clank_vfs::{ResolvedNode, Vfs, VfsError};

static INIT: Once = Once::new();

fn ensure_process_table() {
    INIT.call_once(|| {
        reset_process_table_for_testing();
        init_process_table();
    });
}

fn setup() -> Vfs {
    ensure_process_table();
    Vfs::new(
        std::path::PathBuf::from("/tmp/test-home"),
        std::path::PathBuf::from("/tmp"),
    )
}

/// Helper: insert a process entry using a temporary tokio runtime.
fn insert_process(command: &str, kind: ProcessKind) -> u32 {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let table = process_table();
        let mut guard = table.write().await;
        let pid = guard.allocate_pid();
        guard.insert(ProcessEntry {
            pid,
            ppid: Pid(1),
            state: ProcessState::Running,
            command: command.to_string(),
            start_time: Instant::now(),
            exit_code: None,
            kind,
        });
        pid.0
    })
}

#[test]
fn proc_pid_status_has_expected_fields() {
    let vfs = setup();
    let content = vfs.read("/proc/1/status").unwrap();
    let text = String::from_utf8(content).unwrap();
    assert!(text.contains("Name:\t"), "missing Name field");
    assert!(text.contains("State:\t"), "missing State field");
    assert!(text.contains("Pid:\t"), "missing Pid field");
    assert!(text.contains("PPid:\t"), "missing PPid field");
    assert!(text.contains("ExitCode:\t"), "missing ExitCode field");
    assert!(text.contains("StartTime:\t"), "missing StartTime field");
    assert!(text.contains("Kind:\t"), "missing Kind field");
    assert!(text.contains("Scope:\t"), "missing Scope field");
}

#[test]
fn proc_pid_status_shows_shell_for_pid_1() {
    let vfs = setup();
    let content = vfs.read("/proc/1/status").unwrap();
    let text = String::from_utf8(content).unwrap();
    assert!(text.contains("Name:\tclank"), "PID 1 should be named clank");
    assert!(
        text.contains("State:\trunning (R)"),
        "PID 1 should be running"
    );
    assert!(text.contains("Pid:\t1"), "Should show PID 1");
    assert!(text.contains("PPid:\t0"), "Shell PPid is 0");
    assert!(text.contains("Kind:\tshell"), "PID 1 is shell kind");
}

#[test]
fn proc_pid_cmdline_returns_null_separated_args() {
    let vfs = setup();
    let pid = insert_process(
        "ls -la /tmp",
        ProcessKind::External {
            path: "/usr/bin/ls".to_string(),
        },
    );

    let content = vfs.read(&format!("/proc/{pid}/cmdline")).unwrap();
    let parts: Vec<&[u8]> = content.split(|b| *b == 0).collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0], b"ls");
    assert_eq!(parts[1], b"-la");
    assert_eq!(parts[2], b"/tmp");
}

#[test]
fn proc_clank_system_prompt_returns_content() {
    let vfs = setup();
    let content = vfs.read("/proc/clank/system-prompt").unwrap();
    let text = String::from_utf8(content).unwrap();
    assert!(
        text.contains("clank shell"),
        "should contain shell identifier"
    );
    assert!(text.contains("Processes:"), "should contain process count");
    assert!(text.contains("VFS Layout:"), "should contain VFS layout");
    assert!(text.contains("/proc/"), "layout should mention /proc/");
}

#[test]
fn proc_self_resolves_to_current_pid() {
    let vfs = setup();
    vfs.set_current_pid(1);

    let resolved = vfs.resolve("/proc/self/status").unwrap();
    assert!(matches!(resolved, ResolvedNode::ComputedFile { .. }));

    // Read should return same content as /proc/1/status
    let self_content = vfs.read("/proc/self/status").unwrap();
    let pid1_content = vfs.read("/proc/1/status").unwrap();
    assert_eq!(self_content, pid1_content);
}

#[test]
fn write_to_proc_returns_readonly() {
    let vfs = setup();
    let result = vfs.write("/proc/1/status", b"override");
    assert!(matches!(result, Err(VfsError::ReadOnlyFilesystem(_))));
}

#[test]
fn readdir_proc_lists_pids_and_special_dirs() {
    let vfs = setup();
    let entries = vfs.readdir("/proc").unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();

    assert!(names.contains(&"1"), "should list PID 1");
    assert!(names.contains(&"clank"), "should list clank dir");
    assert!(names.contains(&"self"), "should list self dir");
}

#[test]
fn readdir_proc_pid_shows_fixed_files() {
    let vfs = setup();
    let entries = vfs.readdir("/proc/1").unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"cmdline"));
    assert!(names.contains(&"environ"));
    assert!(names.contains(&"status"));
    assert_eq!(entries.len(), 3);
}

#[test]
fn resolve_nonexistent_pid_file() {
    let vfs = setup();
    let result = vfs.resolve("/proc/1/nonexistent");
    assert!(matches!(result, Err(VfsError::NotFound(_))));
}

#[test]
fn resolve_nonexistent_pid() {
    let vfs = setup();
    let resolved = vfs.resolve("/proc/999");
    assert!(resolved.is_ok());
}
