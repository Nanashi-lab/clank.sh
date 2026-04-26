use clank_core::completion::{CompletionEngine, CompletionRequest};
use clank_core::execution::execute_command;

fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
    });
}

#[tokio::test(flavor = "current_thread")]
async fn first_tab_preserves_ambiguous_input() {
    init_globals();
    let engine = CompletionEngine::new();
    let req = CompletionRequest {
        line: "c".to_string(),
        cursor: 1,
        tab_count: 1,
    };
    let result = engine.complete(&req);
    assert!(result.preserve_input, "first tab should preserve input");
}

#[tokio::test(flavor = "current_thread")]
async fn second_tab_lists_candidates() {
    init_globals();
    let engine = CompletionEngine::new();
    let req = CompletionRequest {
        line: "c".to_string(),
        cursor: 1,
        tab_count: 2,
    };
    let result = engine.complete(&req);
    assert!(
        !result.candidates.is_empty(),
        "second tab should provide deterministic candidate list"
    );
    assert!(result.preserve_input, "listing mode must preserve input");
}

#[tokio::test(flavor = "current_thread")]
async fn execution_still_routes_through_execute_command() {
    init_globals();
    let mut shell = clank_core::create_shell()
        .await
        .expect("shell should create");
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "echo interactive-layer", &params)
        .await
        .expect("command should execute");
    assert!(
        result.is_success(),
        "execute_command wrapper should remain in use"
    );
}
