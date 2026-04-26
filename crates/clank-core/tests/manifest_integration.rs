//! Integration tests for the manifest system: --help interception, type/which/man,
//! manifest-based auth policy, and stub commands.

use clank_core::execution::execute_command;
use std::sync::Mutex;

/// Mutex to serialize tests that mutate global state.
static TEST_MUTEX: Mutex<()> = Mutex::new(());

/// Initialize global singletons exactly once per test binary.
fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
        clank_transcript::init_transcript(clank_transcript::TranscriptConfig::default());
        clank_auth::init_auth();
        clank_manifest::init_manifest_registry();
        clank_builtins::register_manifests();
    });
}

/// Helper: init globals, reset auth, create shell.
async fn setup_exclusive() -> brush_core::Shell {
    init_globals();
    clank_auth::reset_auth_for_testing();
    clank_auth::init_auth();
    clank_core::create_shell()
        .await
        .expect("shell should create")
}

// ============================================================
// --help interception tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn ls_help_prints_help_text() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "ls --help", &params)
        .await
        .expect("ls --help should execute");
    assert!(result.is_success(), "ls --help should exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn grep_help_prints_help_text() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "grep --help", &params)
        .await
        .expect("grep --help should execute");
    assert!(result.is_success(), "grep --help should exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn context_show_help_resolves_subcommand() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "context show --help", &params)
        .await
        .expect("context show --help should execute");
    assert!(result.is_success(), "context show --help should exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn clank_info_help_resolves_subcommand() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "clank info --help", &params)
        .await
        .expect("clank info --help should execute");
    assert!(result.is_success(), "clank info --help should exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn help_with_h_flag_works() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "ls -h", &params)
        .await
        .expect("ls -h should execute");
    assert!(result.is_success(), "ls -h should exit 0");
}

// ============================================================
// type builtin tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn type_ls_shows_builtin() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("type ls", &params)
        .await
        .expect("type ls should execute");
    assert!(result.is_success(), "type ls should exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn type_t_ls_outputs_builtin_word() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("type -t ls", &params)
        .await
        .expect("type -t ls should execute");
    assert!(result.is_success(), "type -t ls should exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn type_nonexistent_exits_1() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("type nonexistent_cmd_xyz", &params)
        .await
        .expect("type nonexistent should execute");
    assert!(
        !result.is_success(),
        "type nonexistent should exit non-zero"
    );
}

// ============================================================
// which builtin tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn which_nonexistent_returns_nothing() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    // A command that doesn't exist anywhere should exit non-zero
    let result = shell
        .run_string("which nonexistent_cmd_xyz_12345", &params)
        .await
        .expect("which should execute");
    assert!(
        !result.is_success(),
        "which nonexistent should exit non-zero"
    );
}

// ============================================================
// man builtin tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn man_grep_prints_manpage() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("man grep", &params)
        .await
        .expect("man grep should execute");
    assert!(result.is_success(), "man grep should exit 0");
}

#[tokio::test(flavor = "current_thread")]
async fn man_nonexistent_exits_1() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("man nonexistent_cmd_xyz", &params)
        .await
        .expect("man nonexistent should execute");
    assert!(!result.is_success(), "man nonexistent should exit non-zero");
}

// ============================================================
// Stub command tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn sed_prints_not_yet_implemented() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("sed s/a/b/ file", &params)
        .await
        .expect("sed should execute");
    assert_eq!(u8::from(result.exit_code), 127, "sed stub should exit 127");
}

#[tokio::test(flavor = "current_thread")]
async fn curl_prints_requires_phase_7() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    // curl is Confirm policy -- need to handle auth
    // Since we don't have interactive confirm in tests, use sudo prefix
    let result = execute_command(&mut shell, "sudo curl https://example.com", &params)
        .await
        .expect("curl should execute");
    assert_eq!(u8::from(result.exit_code), 127, "curl stub should exit 127");
}

// ============================================================
// Manifest-based auth policy tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn manifest_policy_for_source_is_sudo_only() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    // source without sudo should be denied (SudoOnly policy from manifest)
    let result = execute_command(&mut shell, "source nonexistent.sh", &params)
        .await
        .expect("source should execute");
    assert_eq!(
        u8::from(result.exit_code),
        5,
        "source without sudo should be denied (exit 5)"
    );
}
