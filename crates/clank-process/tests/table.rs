use clank_process::{ExitCode, Pid, ProcessEntry, ProcessKind, ProcessState, ProcessTable};
use std::time::Instant;

#[test]
fn new_table_has_pid_1_shell() {
    let table = ProcessTable::new();
    let shell = table.get(Pid(1)).expect("PID 1 should exist");
    assert_eq!(shell.pid, Pid(1));
    assert_eq!(shell.state, ProcessState::Running);
    assert_eq!(shell.command, "clank");
    assert!(matches!(shell.kind, ProcessKind::Shell));
}

#[test]
fn insert_and_get_by_pid() {
    let mut table = ProcessTable::new();
    let pid = table.allocate_pid();

    let entry = ProcessEntry {
        pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "ls".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::External {
            path: "/usr/bin/ls".to_string(),
        },
    };
    table.insert(entry);

    let found = table.get(pid).unwrap();
    assert_eq!(found.pid, pid);
    assert_eq!(found.command, "ls");
}

#[test]
fn transition_to_zombie_sets_state_and_exit_code() {
    let mut table = ProcessTable::new();
    let pid = table.allocate_pid();

    table.insert(ProcessEntry {
        pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "fail".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::Builtin {
            name: "fail".to_string(),
        },
    });

    table.transition_to_zombie(pid, ExitCode::Error);

    let entry = table.get(pid).unwrap();
    assert_eq!(entry.state, ProcessState::Zombie);
    assert_eq!(entry.exit_code, Some(ExitCode::Error));
}

#[test]
fn reap_returns_exit_code_and_removes() {
    let mut table = ProcessTable::new();
    let pid = table.allocate_pid();

    table.insert(ProcessEntry {
        pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "done".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::Builtin {
            name: "done".to_string(),
        },
    });

    table.transition_to_zombie(pid, ExitCode::Success);
    let code = table.reap(pid);
    assert_eq!(code, Some(ExitCode::Success));

    // Entry should be removed
    assert!(table.get(pid).is_none());
}

#[test]
fn reap_on_running_returns_none() {
    let mut table = ProcessTable::new();
    let pid = table.allocate_pid();

    table.insert(ProcessEntry {
        pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "running".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::Builtin {
            name: "running".to_string(),
        },
    });

    assert!(table.reap(pid).is_none());
    // Entry should still exist
    assert!(table.get(pid).is_some());
}

#[test]
fn reap_on_nonexistent_pid_returns_none() {
    let mut table = ProcessTable::new();
    assert!(table.reap(Pid(9999)).is_none());
}

#[test]
fn zombie_eviction_at_1024_cap() {
    let mut table = ProcessTable::new();

    // Insert 1025 zombie entries
    for _ in 0..1025 {
        let pid = table.allocate_pid();
        table.insert(ProcessEntry {
            pid,
            ppid: Pid(1),
            state: ProcessState::Running,
            command: "zombie".to_string(),
            start_time: Instant::now(),
            exit_code: None,
            kind: ProcessKind::Builtin {
                name: "zombie".to_string(),
            },
        });
        table.transition_to_zombie(pid, ExitCode::Success);
    }

    // Count zombies in the table
    let zombie_count = table
        .list()
        .filter(|e| e.state == ProcessState::Zombie)
        .count();
    assert!(
        zombie_count <= 1024,
        "Zombie count {zombie_count} should be <= 1024"
    );

    // The oldest zombie (PID 2) should have been evicted
    assert!(
        table.get(Pid(2)).is_none(),
        "Oldest zombie PID 2 should be evicted"
    );
}

#[test]
fn list_returns_all_entries() {
    let mut table = ProcessTable::new();
    let pid1 = table.allocate_pid();
    let pid2 = table.allocate_pid();

    for pid in [pid1, pid2] {
        table.insert(ProcessEntry {
            pid,
            ppid: Pid(1),
            state: ProcessState::Running,
            command: format!("cmd-{}", pid.0),
            start_time: Instant::now(),
            exit_code: None,
            kind: ProcessKind::Builtin {
                name: "test".to_string(),
            },
        });
    }

    // PID 1 (shell) + 2 inserted = 3 total
    assert_eq!(table.list().count(), 3);
}

#[test]
fn transition_to_zombie_nonexistent_pid_returns_false() {
    let mut table = ProcessTable::new();
    assert!(!table.transition_to_zombie(Pid(999), ExitCode::Error));
}

#[test]
fn double_transition_to_zombie_returns_false_second_time() {
    let mut table = ProcessTable::new();
    let pid = table.allocate_pid();

    table.insert(ProcessEntry {
        pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "test".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::Builtin {
            name: "test".to_string(),
        },
    });

    assert!(table.transition_to_zombie(pid, ExitCode::Success));
    // Second transition should be rejected (already zombie)
    assert!(!table.transition_to_zombie(pid, ExitCode::Error));
    // Exit code should remain from first transition
    assert_eq!(table.get(pid).unwrap().exit_code, Some(ExitCode::Success));
}

#[test]
fn reap_then_reap_again_returns_none() {
    let mut table = ProcessTable::new();
    let pid = table.allocate_pid();

    table.insert(ProcessEntry {
        pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "done".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::Builtin {
            name: "done".to_string(),
        },
    });

    table.transition_to_zombie(pid, ExitCode::Success);
    assert_eq!(table.reap(pid), Some(ExitCode::Success));
    // Second reap returns None (already removed)
    assert_eq!(table.reap(pid), None);
}

#[test]
fn kill_transitions_to_zombie_with_interrupted() {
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

    let entry = table.get(pid).unwrap();
    assert_eq!(entry.state, ProcessState::Zombie);
    assert_eq!(entry.exit_code, Some(ExitCode::Interrupted));
}

#[test]
fn kill_nonexistent_pid_is_harmless() {
    let mut table = ProcessTable::new();
    // Should not panic
    table.kill(Pid(999));
}

#[test]
fn zombie_eviction_preserves_running_processes() {
    let mut table = ProcessTable::new();

    // Insert a running process
    let running_pid = table.allocate_pid();
    table.insert(ProcessEntry {
        pid: running_pid,
        ppid: Pid(1),
        state: ProcessState::Running,
        command: "long-running".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: ProcessKind::External {
            path: "long-running".to_string(),
        },
    });

    // Fill up with zombies past the cap
    for _ in 0..1025 {
        let pid = table.allocate_pid();
        table.insert(ProcessEntry {
            pid,
            ppid: Pid(1),
            state: ProcessState::Running,
            command: "zombie".to_string(),
            start_time: Instant::now(),
            exit_code: None,
            kind: ProcessKind::Builtin {
                name: "zombie".to_string(),
            },
        });
        table.transition_to_zombie(pid, ExitCode::Success);
    }

    // Running process should still be in the table
    assert!(
        table.get(running_pid).is_some(),
        "Running process should survive zombie eviction"
    );
    assert_eq!(table.get(running_pid).unwrap().state, ProcessState::Running);
}
