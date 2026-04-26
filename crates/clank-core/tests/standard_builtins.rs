use clank_core::create_shell;

#[tokio::test(flavor = "current_thread")]
async fn echo_hello_succeeds() {
    let mut shell = create_shell().await.expect("shell should create");
    let params = shell.default_exec_params();
    let result = shell
        .run_string("echo hello", &params)
        .await
        .expect("echo should execute");
    assert!(result.is_success(), "echo should exit with code 0");
}

#[tokio::test(flavor = "current_thread")]
async fn type_echo_succeeds() {
    let mut shell = create_shell().await.expect("shell should create");
    let params = shell.default_exec_params();
    let result = shell
        .run_string("type echo", &params)
        .await
        .expect("type echo should execute");
    assert!(result.is_success(), "type echo should exit with code 0");
}

#[tokio::test(flavor = "current_thread")]
async fn true_exits_zero() {
    let mut shell = create_shell().await.expect("shell should create");
    let params = shell.default_exec_params();
    let result = shell
        .run_string("true", &params)
        .await
        .expect("true should execute");
    assert!(result.is_success(), "true should exit with code 0");
}

#[tokio::test(flavor = "current_thread")]
async fn false_exits_nonzero() {
    let mut shell = create_shell().await.expect("shell should create");
    let params = shell.default_exec_params();
    let result = shell
        .run_string("false", &params)
        .await
        .expect("false should execute");
    assert!(!result.is_success(), "false should exit with non-zero code");
}
