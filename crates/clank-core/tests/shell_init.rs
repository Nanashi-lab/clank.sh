use clank_core::create_shell;

#[tokio::test(flavor = "current_thread")]
async fn shell_creates_successfully() {
    let shell = create_shell().await.expect("shell should create");
    assert_eq!(
        shell.shell_name.as_deref(),
        Some("clank"),
        "shell name should be 'clank'"
    );
}
