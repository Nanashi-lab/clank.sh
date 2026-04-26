use clank_process::{ExitCode, Pid, ProcessEntry, ProcessKind, ProcessState, ProcessTable};
use std::time::Instant;

#[test]
fn as_char_returns_correct_characters() {
    assert_eq!(ProcessState::Running.as_char(), 'R');
    assert_eq!(ProcessState::Sleeping.as_char(), 'S');
    assert_eq!(ProcessState::Suspended.as_char(), 'T');
    assert_eq!(ProcessState::Zombie.as_char(), 'Z');
    assert_eq!(ProcessState::Pending.as_char(), 'P');
}

#[test]
fn new_entry_starts_running_transitions_to_zombie() {
    let mut table = ProcessTable::new();
    let pid = table.allocate_pid();

    let entry = ProcessEntry {
        pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "test".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::Builtin {
            name: "test".to_string(),
        },
    };
    table.insert(entry);

    // Starts in Running
    assert_eq!(table.get(pid).unwrap().state, ProcessState::Running);

    // Transition to Zombie
    table.transition_to_zombie(pid, ExitCode::Success);
    let entry = table.get(pid).unwrap();
    assert_eq!(entry.state, ProcessState::Zombie);
    assert_eq!(entry.exit_code, Some(ExitCode::Success));
}

#[test]
fn process_kind_status_returns_entry_state() {
    let entry = ProcessEntry {
        pid: Pid(5),
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "echo".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::Builtin {
            name: "echo".to_string(),
        },
    };
    assert_eq!(entry.kind.status(&entry), ProcessState::Running);
}

#[tokio::test]
async fn process_kind_wait_is_noop() {
    let kind = ProcessKind::Shell;
    // Should complete immediately without blocking
    kind.wait().await;
}

#[test]
fn table_kill_transitions_to_zombie_with_interrupted() {
    let mut table = ProcessTable::new();
    let pid = table.allocate_pid();

    table.insert(ProcessEntry {
        pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "sleep".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::External {
            path: "/usr/bin/sleep".to_string(),
        },
    });

    table.kill(pid);

    let killed = table.get(pid).unwrap();
    assert_eq!(killed.state, ProcessState::Zombie);
    assert_eq!(killed.exit_code, Some(ExitCode::Interrupted));
}
