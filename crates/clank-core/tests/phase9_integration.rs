//! Phase 9 integration coverage.
//! Native run: `cargo test -p clank-core --test phase9_integration`
//! Wasm run: `cargo test -p clank-core --test phase9_integration --target wasm32-wasip2`

use clank_core::completion::{CompletionEngine, CompletionRequest};
use clank_core::execution::execute_command;

fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
        clank_transcript::init_transcript(clank_transcript::TranscriptConfig::default());
    });
}

#[tokio::test(flavor = "current_thread")]
async fn job_lifecycle_background_to_wait_and_kill() {
    init_globals();
    let mut shell = clank_core::create_shell()
        .await
        .expect("shell should create");
    let params = shell.default_exec_params();

    let start = execute_command(&mut shell, "sleep 0.01 &", &params)
        .await
        .expect("start background");
    assert!(start.is_success());

    let jobs = execute_command(&mut shell, "jobs", &params)
        .await
        .expect("jobs should run");
    assert!(jobs.is_success());

    let bg = execute_command(&mut shell, "bg %+", &params)
        .await
        .expect("bg should run");
    assert!(bg.is_success());

    let wait = execute_command(&mut shell, "wait %+", &params)
        .await
        .expect("wait should run");
    assert!(wait.is_success());

    execute_command(&mut shell, "sleep 0.01 &", &params)
        .await
        .expect("second background");
    let kill = execute_command(&mut shell, "sudo kill %+", &params)
        .await
        .expect("kill should run");
    assert!(kill.is_success());
}

#[tokio::test(flavor = "current_thread")]
async fn history_completion_and_ps_modes_coexist() {
    init_globals();
    let mut shell = clank_core::create_shell()
        .await
        .expect("shell should create");
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo first", &params)
        .await
        .expect("echo first");
    let history = execute_command(&mut shell, "history", &params)
        .await
        .expect("history command");
    assert!(history.is_success());

    let ps_aux = execute_command(&mut shell, "ps aux", &params)
        .await
        .expect("ps aux");
    let ps_ef = execute_command(&mut shell, "ps -ef", &params)
        .await
        .expect("ps -ef");
    assert!(ps_aux.is_success());
    assert!(ps_ef.is_success());

    let engine = CompletionEngine::new();
    let first = engine.complete(&CompletionRequest {
        line: "c".to_string(),
        cursor: 1,
        tab_count: 1,
    });
    let second = engine.complete(&CompletionRequest {
        line: "c".to_string(),
        cursor: 1,
        tab_count: 2,
    });
    assert!(first.preserve_input, "first tab preserves input");
    assert!(
        !second.candidates.is_empty(),
        "second tab returns deterministic list"
    );
}

#[cfg(target_family = "wasm")]
#[tokio::test(flavor = "current_thread")]
async fn wasm_core_invariants() {
    init_globals();
    let engine = CompletionEngine::new();
    let result = engine.complete(&CompletionRequest {
        line: "a".to_string(),
        cursor: 1,
        tab_count: 2,
    });
    assert!(result.preserve_input);
}
