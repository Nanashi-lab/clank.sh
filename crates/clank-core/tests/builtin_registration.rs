use clank_core::create_shell;

#[tokio::test(flavor = "current_thread")]
async fn clank_info_executes_successfully() {
    let mut shell = create_shell().await.expect("shell should create");
    let params = shell.default_exec_params();
    let result = shell
        .run_string("clank info", &params)
        .await
        .expect("clank info should execute");
    assert!(result.is_success(), "clank info should exit with code 0");
}

#[tokio::test(flavor = "current_thread")]
async fn clank_unknown_subcommand_fails() {
    let mut shell = create_shell().await.expect("shell should create");
    let params = shell.default_exec_params();
    let result = shell
        .run_string("clank nonexistent", &params)
        .await
        .expect("command should execute without error");
    assert!(!result.is_success(), "unknown subcommand should fail");
}
