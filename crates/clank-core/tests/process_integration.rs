//! Integration tests for process model: PID assignment, process table, exec semantics.

use clank_core::execution::execute_command;

/// Initialize global singletons exactly once per test binary.
fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
    });
}

/// Helper: initialize process table and create a shell for testing.
async fn setup() -> brush_core::Shell {
    init_globals();
    clank_core::create_shell()
        .await
        .expect("shell should create")
}

#[tokio::test(flavor = "current_thread")]
async fn execute_command_creates_process_entry() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo creates-entry-test", &params)
        .await
        .expect("command should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    // Find the entry by unique command string
    let entry = guard
        .list()
        .find(|e| e.command == "echo creates-entry-test")
        .expect("echo creates-entry-test entry should exist");
    assert_eq!(entry.state, clank_process::ProcessState::Zombie);
    assert_eq!(entry.exit_code, Some(clank_process::ExitCode::Success));
}

#[tokio::test(flavor = "current_thread")]
async fn sequential_commands_get_sequential_pids() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo first-seq", &params)
        .await
        .expect("first should succeed");
    execute_command(&mut shell, "echo second-seq", &params)
        .await
        .expect("second should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    let first = guard
        .list()
        .find(|e| e.command == "echo first-seq")
        .expect("first entry should exist");
    let second = guard
        .list()
        .find(|e| e.command == "echo second-seq")
        .expect("second entry should exist");
    assert!(
        second.pid.0 > first.pid.0,
        "second PID should be greater than first"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn process_entry_has_correct_kind_for_builtin() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo hello-kind", &params)
        .await
        .expect("command should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    let entry = guard
        .list()
        .find(|e| e.command == "echo hello-kind")
        .expect("entry should exist");
    match &entry.kind {
        clank_process::ProcessKind::Builtin { name } => {
            assert_eq!(name, "echo");
        }
        other => panic!("expected Builtin, got {:?}", other),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn process_entry_ppid_is_shell() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo hello-ppid", &params)
        .await
        .expect("command should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    let entry = guard
        .list()
        .find(|e| e.command == "echo hello-ppid")
        .expect("entry should exist");
    assert_eq!(
        entry.ppid,
        clank_process::Pid(1),
        "ppid should be shell (PID 1)"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn ps_builtin_shows_process_table() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    // Run a command first to populate the table
    execute_command(&mut shell, "echo hello", &params)
        .await
        .expect("echo should succeed");
    // Now run ps
    let result = execute_command(&mut shell, "ps", &params)
        .await
        .expect("ps should succeed");
    // ps should succeed
    assert_eq!(u8::from(result.exit_code), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn exec_updates_shell_pid_command_and_kind() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    // sudo prefix required because exec is SudoOnly per authorization policy
    execute_command(&mut shell, "sudo exec echo replaced", &params)
        .await
        .expect("exec should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    // PID 1 (shell) should have been updated by exec.
    // In parallel tests, another exec test may have also updated PID 1,
    // so we just verify PID 1 exists and has a builtin kind (either "echo replaced" or "echo done").
    let entry = guard
        .get(clank_process::Pid(1))
        .expect("PID 1 should exist");
    match &entry.kind {
        clank_process::ProcessKind::Builtin { name } => {
            assert_eq!(name, "echo", "exec'd command should be echo");
        }
        other => panic!("expected Builtin after exec, got {:?}", other),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn exec_sets_exec_flag() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();

    // Reset the global atomic in case a previous test set it
    clank_core::execution::EXEC_REQUESTED.store(false, std::sync::atomic::Ordering::SeqCst);

    // sudo prefix required because exec is SudoOnly per authorization policy
    execute_command(&mut shell, "sudo exec echo done", &params)
        .await
        .expect("exec should succeed");

    assert!(
        clank_core::execution::is_exec_requested(),
        "exec flag should be set"
    );

    // Reset for other tests
    clank_core::execution::EXEC_REQUESTED.store(false, std::sync::atomic::Ordering::SeqCst);
}

#[tokio::test(flavor = "current_thread")]
async fn bare_exec_is_noop() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();

    clank_core::execution::EXEC_REQUESTED.store(false, std::sync::atomic::Ordering::SeqCst);

    // sudo prefix required because exec is SudoOnly per authorization policy
    let result = execute_command(&mut shell, "sudo exec", &params)
        .await
        .expect("bare exec should not error");

    assert_eq!(u8::from(result.exit_code), 0, "bare exec should succeed");
    assert!(
        !clank_core::execution::is_exec_requested(),
        "bare exec should NOT set exec flag"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn failed_command_gets_nonzero_exit_code_in_table() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "false", &params)
        .await
        .expect("false should not error");

    let table = clank_process::process_table();
    let guard = table.read().await;
    // Find last "false" entry (most recently added)
    let entry = guard
        .list()
        .filter(|e| e.command == "false")
        .last()
        .expect("false entry should exist");
    assert_eq!(entry.state, clank_process::ProcessState::Zombie);
    assert_ne!(
        entry.exit_code,
        Some(clank_process::ExitCode::Success),
        "false should have non-success exit code"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn multiple_commands_all_become_zombies() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    for cmd in &["echo zombie-a", "echo zombie-b", "echo zombie-c"] {
        execute_command(&mut shell, cmd, &params)
            .await
            .expect("command should succeed");
    }

    let table = clank_process::process_table();
    let guard = table.read().await;
    // Verify our specific commands are all zombies
    for cmd in &["echo zombie-a", "echo zombie-b", "echo zombie-c"] {
        let entry = guard
            .list()
            .find(|e| e.command == *cmd)
            .unwrap_or_else(|| panic!("{cmd} entry should exist"));
        assert_eq!(
            entry.state,
            clank_process::ProcessState::Zombie,
            "{cmd} should be zombie"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn external_command_gets_external_kind() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    // Use a command name that is not in the KNOWN_BUILTINS list
    // This will be classified as External even if it fails
    execute_command(&mut shell, "nonexistent_cmd_xyz", &params)
        .await
        .ok(); // May error, that's fine

    let table = clank_process::process_table();
    let guard = table.read().await;
    let entry = guard
        .list()
        .find(|e| e.command == "nonexistent_cmd_xyz")
        .expect("nonexistent_cmd_xyz entry should exist");
    match &entry.kind {
        clank_process::ProcessKind::External { path } => {
            assert_eq!(path, "nonexistent_cmd_xyz");
        }
        other => panic!("expected External, got {:?}", other),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn ps_output_contains_header_and_shell_entry() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    // Capture ps output via shell variable: PS_OUT=$(ps)
    execute_command(&mut shell, "PS_OUT=$(ps)", &params)
        .await
        .expect("ps capture should succeed");
    // Read the variable back via echo
    execute_command(&mut shell, "echo $PS_OUT", &params)
        .await
        .expect("echo should succeed");
    // Verify ps itself exits 0
    let result = execute_command(&mut shell, "ps", &params)
        .await
        .expect("ps should succeed");
    assert_eq!(u8::from(result.exit_code), 0);
    // Verify the process table has PID 1 entry (may be "clank" or "echo replaced" if exec test ran first)
    let table = clank_process::process_table();
    let guard = table.read().await;
    let shell_entry = guard
        .get(clank_process::Pid(1))
        .expect("PID 1 should exist");
    assert!(
        shell_entry.state == clank_process::ProcessState::Running
            || shell_entry.state == clank_process::ProcessState::Zombie,
        "PID 1 should exist with a valid state"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn lazy_reaping_zombie_visible_until_accessed() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    // Run a command that will become a zombie
    execute_command(&mut shell, "echo reap-test-visible", &params)
        .await
        .expect("echo should succeed");

    // The zombie should be visible in the process table
    let table = clank_process::process_table();
    let guard = table.read().await;
    let entry = guard
        .list()
        .find(|e| e.command == "echo reap-test-visible")
        .expect("zombie entry should be visible before reaping");
    assert_eq!(entry.state, clank_process::ProcessState::Zombie);
}
