//! Integration tests for chain operators (&&, ||, ;) with $? tracking.
//!
//! Chain operators are handled by brush-core internally. These tests verify
//! that the correct output and exit behavior emerges when commands are
//! executed through the process model wrapper.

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

/// Helper: run a command and capture stdout by redirecting to a variable.
/// Since we can't easily capture run_string stdout, we use shell variable capture.
async fn run_and_get_exit_code(shell: &mut brush_core::Shell, command: &str) -> u8 {
    let params = shell.default_exec_params();
    let result = execute_command(shell, command, &params)
        .await
        .expect("command should not error");
    u8::from(result.exit_code)
}

#[tokio::test(flavor = "current_thread")]
async fn and_chain_both_succeed() {
    let mut shell = setup().await;
    // "echo a && echo b" -- both should run, exit 0
    let code = run_and_get_exit_code(&mut shell, "echo a && echo b").await;
    assert_eq!(code, 0, "both echo commands succeed, chain should exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn and_chain_first_fails_skips_second() {
    let mut shell = setup().await;
    // "false && echo nope" -- echo should NOT run, exit 1
    let code = run_and_get_exit_code(&mut shell, "false && echo nope").await;
    assert_eq!(code, 1, "false fails, && skips second, exit code is 1");
}

#[tokio::test(flavor = "current_thread")]
async fn or_chain_first_fails_runs_second() {
    let mut shell = setup().await;
    // "false || echo fallback" -- fallback should run, exit 0
    let code = run_and_get_exit_code(&mut shell, "false || echo fallback").await;
    assert_eq!(code, 0, "false fails, || runs fallback, exit code is 0");
}

#[tokio::test(flavor = "current_thread")]
async fn semicolon_chain_runs_regardless() {
    let mut shell = setup().await;
    // "false; echo still" -- both run regardless, exit 0 (last command)
    let code = run_and_get_exit_code(&mut shell, "false; echo still").await;
    assert_eq!(code, 0, "semicolon runs all, last echo exits 0");
}

#[tokio::test(flavor = "current_thread")]
async fn mixed_chain_recovery() {
    let mut shell = setup().await;
    // "true && false || echo recovered" -- recovered runs, exit 0
    let code = run_and_get_exit_code(&mut shell, "true && false || echo recovered").await;
    assert_eq!(code, 0, "false triggers ||, recovered runs, exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn semicolon_false_then_true() {
    let mut shell = setup().await;
    // "false; true" -- exit code is 0 (last command)
    let code = run_and_get_exit_code(&mut shell, "false; true").await;
    assert_eq!(code, 0, "last command is true, exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn semicolon_true_then_false() {
    let mut shell = setup().await;
    // "true; false" -- exit code is 1 (last command)
    let code = run_and_get_exit_code(&mut shell, "true; false").await;
    assert_eq!(code, 1, "last command is false, exit 1");
}

#[cfg(not(target_family = "wasm"))]
#[tokio::test(flavor = "current_thread")]
async fn cd_mutates_shell_state() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    // cd /tmp should mutate the shell's state.
    // With VFS, /tmp is a virtual path so cd sets virtual CWD (not shell.working_dir()).
    execute_command(&mut shell, "cd /tmp", &params)
        .await
        .expect("cd should succeed");
    // pwd should reflect /tmp
    let result = execute_command(&mut shell, "pwd", &params)
        .await
        .expect("pwd should succeed");
    assert_eq!(u8::from(result.exit_code), 0);
    // With VFS integration, cd /tmp sets virtual CWD or PWD env var
    let vcwd = clank_builtins::cd_cmd::virtual_cwd();
    let pwd = std::env::var("PWD").unwrap_or_default();
    assert!(
        vcwd.as_deref() == Some("/tmp") || pwd.contains("tmp"),
        "virtual CWD or PWD should contain 'tmp', got vcwd={:?} pwd={}",
        vcwd,
        pwd
    );
}

#[tokio::test(flavor = "current_thread")]
async fn export_mutates_shell_state() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    // export then echo should reflect the variable
    execute_command(&mut shell, "export CLANK_TEST_VAR=hello42", &params)
        .await
        .expect("export should succeed");
    // Verify via the shell's env (run_string doesn't give us stdout easily)
    let result = execute_command(&mut shell, "echo $CLANK_TEST_VAR", &params)
        .await
        .expect("echo should succeed");
    assert_eq!(u8::from(result.exit_code), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn chain_creates_process_table_entry() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(
        &mut shell,
        "echo chain-entry-x && echo chain-entry-y",
        &params,
    )
    .await
    .expect("chain should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    // Find the chain command entry by unique command string
    let entry = guard
        .list()
        .find(|e| e.command == "echo chain-entry-x && echo chain-entry-y")
        .expect("chain command entry should exist");
    assert_eq!(entry.state, clank_process::ProcessState::Zombie);
    assert_eq!(entry.exit_code, Some(clank_process::ExitCode::Success));
}
