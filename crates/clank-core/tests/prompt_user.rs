//! Integration tests for prompt-user flow.

use clank_core::execution::execute_command;
use clank_process::ProcessState;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::sync::Mutex;
use std::time::Duration;

static TEST_MUTEX: Mutex<()> = Mutex::new(());

fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
        clank_transcript::init_transcript(clank_transcript::TranscriptConfig::default());
        clank_auth::init_auth();
    });
}

async fn setup_shell() -> brush_core::Shell {
    init_globals();
    clank_process::reset_process_table_for_testing();
    clank_process::init_process_table();
    clank_auth::reset_auth_for_testing();
    clank_auth::init_auth();
    clank_core::create_shell()
        .await
        .expect("shell should create")
}

#[tokio::test(flavor = "current_thread")]
async fn prompt_user_writes_response_to_stdout() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    let shell = setup_shell().await;
    let params = shell.default_exec_params();

    // test hook in prompt-user avoids blocking stdin in tests
    unsafe {
        std::env::set_var("CLANK_PROMPT_USER_TEST_INPUT", "yes");
        std::env::set_var("CLANK_PROMPT_USER_TEST_DELAY_MS", "75");
    }

    let mut running_shell = shell;
    let handle = tokio::spawn(async move {
        execute_command(
            &mut running_shell,
            "prompt-user --confirm Continue?",
            &params,
        )
        .await
        .expect("prompt-user should return")
    });

    tokio::time::sleep(Duration::from_millis(20)).await;
    let has_pending = {
        let table = clank_process::process_table();
        let guard = table.read().await;
        guard.list().any(|entry| {
            entry.command.contains("prompt-user") && entry.state == ProcessState::Pending
        })
    };

    let result = handle.await.expect("join prompt-user task");

    unsafe {
        std::env::remove_var("CLANK_PROMPT_USER_TEST_INPUT");
        std::env::remove_var("CLANK_PROMPT_USER_TEST_DELAY_MS");
    }

    assert!(
        has_pending,
        "prompt-user should enter Pending while waiting"
    );
    assert_eq!(u8::from(result.exit_code), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn prompt_user_ctrl_c_exits_130() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    let mut shell = setup_shell().await;
    let params = shell.default_exec_params();

    unsafe {
        std::env::set_var("CLANK_PROMPT_USER_TEST_INPUT", "__CTRL_C__");
    }
    let result = execute_command(&mut shell, "prompt-user Continue?", &params)
        .await
        .expect("prompt-user should return");
    unsafe {
        std::env::remove_var("CLANK_PROMPT_USER_TEST_INPUT");
    }

    assert_eq!(u8::from(result.exit_code), 130);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn prompt_user_renders_markdown_from_stdin() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    let mut shell = setup_shell().await;
    let params = shell.default_exec_params();

    let stderr_path = std::env::temp_dir().join(format!(
        "clank_prompt_user_stderr_{}_{}",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));

    unsafe {
        std::env::set_var("CLANK_PROMPT_USER_TEST_INPUT", "yes");
        std::env::set_var(
            "CLANK_PROMPT_USER_TEST_STDIN_MARKDOWN",
            "## piped markdown\n\n- rendered",
        );
    }

    let command = format!("prompt-user \"argv fallback\" 2> {}", stderr_path.display());
    let result = execute_command(&mut shell, &command, &params)
        .await
        .expect("prompt-user should return");

    unsafe {
        std::env::remove_var("CLANK_PROMPT_USER_TEST_INPUT");
        std::env::remove_var("CLANK_PROMPT_USER_TEST_STDIN_MARKDOWN");
    }

    assert_eq!(u8::from(result.exit_code), 0);

    let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
    let _ = fs::remove_file(&stderr_path);
    assert!(
        stderr.contains("piped markdown"),
        "expected rendered markdown prompt text in stderr, got: {stderr}"
    );
    assert!(
        !stderr.contains("argv fallback"),
        "expected argv prompt to be ignored when stdin markdown is present"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn prompt_user_non_interactive_without_response_tty_exits_2() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    let mut shell = setup_shell().await;
    let params = shell.default_exec_params();

    let stderr_path = std::env::temp_dir().join(format!(
        "clank_prompt_user_non_tty_stderr_{}",
        std::process::id()
    ));

    // Force the no-response-channel path even when `cargo test` is run from an
    // interactive terminal with a controlling /dev/tty.
    unsafe {
        std::env::set_var("CLANK_PROMPT_USER_TEST_DISABLE_RESPONSE_TTY", "1");
    }

    let command = format!("prompt-user Continue? 2> {}", stderr_path.display());
    let result = execute_command(&mut shell, &command, &params)
        .await
        .expect("prompt-user should return");

    unsafe {
        std::env::remove_var("CLANK_PROMPT_USER_TEST_DISABLE_RESPONSE_TTY");
    }

    assert_eq!(u8::from(result.exit_code), 2);

    let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
    let _ = fs::remove_file(&stderr_path);
    assert!(
        stderr.contains("prompt-user: stdin is not a TTY"),
        "expected clear non-interactive error message, got: {stderr}"
    );
}
