//! Integration tests for pipeline PID modeling with parent-child tree.
//!
//! Pipeline execution requires OS pipe support, which is not available on WASM.
//! These tests are native-only.

#![cfg(not(target_family = "wasm"))]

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
async fn pipeline_creates_parent_pid() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo hello | cat", &params)
        .await
        .expect("pipeline should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    // Find the pipeline parent by command string
    let entry = guard
        .list()
        .find(|e| e.command == "echo hello | cat")
        .expect("pipeline entry should exist");
    match &entry.kind {
        clank_process::ProcessKind::Pipeline { children } => {
            assert_eq!(children.len(), 2, "pipeline should have 2 children");
        }
        other => panic!("expected Pipeline, got {:?}", other),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn pipeline_children_have_correct_ppid() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo pipe-ppid | cat", &params)
        .await
        .expect("pipeline should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    // Find the pipeline parent
    let parent = guard
        .list()
        .find(|e| e.command == "echo pipe-ppid | cat")
        .expect("pipeline entry should exist");
    let parent_pid = parent.pid;

    // Find children by ppid
    let children: Vec<_> = guard.list().filter(|e| e.ppid == parent_pid).collect();
    assert_eq!(children.len(), 2, "pipeline should have 2 children");
    for child in &children {
        assert_eq!(
            child.ppid, parent_pid,
            "child ppid should be pipeline parent"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn pipeline_children_are_zombies() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo pipe-zombie | cat", &params)
        .await
        .expect("pipeline should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    let parent = guard
        .list()
        .find(|e| e.command == "echo pipe-zombie | cat")
        .expect("pipeline entry should exist");
    let children: Vec<_> = guard.list().filter(|e| e.ppid == parent.pid).collect();
    assert_eq!(children.len(), 2);
    for child in &children {
        assert_eq!(child.state, clank_process::ProcessState::Zombie);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn three_segment_pipeline_has_three_children() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo a | grep a | cat", &params)
        .await
        .expect("3-segment pipeline should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    let entry = guard
        .list()
        .find(|e| e.command == "echo a | grep a | cat")
        .expect("pipeline entry should exist");
    match &entry.kind {
        clank_process::ProcessKind::Pipeline { children } => {
            assert_eq!(children.len(), 3, "pipeline should have 3 children");
        }
        other => panic!("expected Pipeline, got {:?}", other),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn pipeline_exit_code_is_last_segment_success() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "echo pipe-exit-ok | true", &params)
        .await
        .expect("pipeline should succeed");
    assert_eq!(
        u8::from(result.exit_code),
        0,
        "pipeline ending with true should exit 0"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn pipeline_exit_code_is_last_segment_failure() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "echo pipe-exit-fail | false", &params)
        .await
        .expect("pipeline should not error");
    assert_ne!(
        u8::from(result.exit_code),
        0,
        "pipeline ending with false should exit non-zero"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn pipeline_parent_is_zombie_after_completion() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo parent-z | cat", &params)
        .await
        .expect("pipeline should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    let parent = guard
        .list()
        .find(|e| e.command == "echo parent-z | cat")
        .expect("pipeline entry should exist");
    assert_eq!(
        parent.state,
        clank_process::ProcessState::Zombie,
        "pipeline parent should be zombie"
    );
}
