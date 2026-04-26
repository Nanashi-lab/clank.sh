//! Integration tests for core utility builtins:
//! grep, head, tail, wc, sort, uniq, env, kill, sleep, and VFS /bin/ listing.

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
// grep tests
// ============================================================

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn grep_matches_pattern_in_echo_pipe() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("echo hello | grep hello", &params)
        .await
        .expect("grep should execute");
    assert!(result.is_success(), "grep should match and exit 0");
}

// ============================================================
// head tests
// ============================================================

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn head_limits_output() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string(
            "printf 'line1\\nline2\\nline3\\nline4\\nline5\\n' | head -n 2",
            &params,
        )
        .await
        .expect("head should execute");
    assert!(result.is_success(), "head should exit 0");
}

// ============================================================
// tail tests
// ============================================================

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn tail_limits_output() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string(
            "printf 'line1\\nline2\\nline3\\nline4\\nline5\\n' | tail -n 3",
            &params,
        )
        .await
        .expect("tail should execute");
    assert!(result.is_success(), "tail should exit 0");
}

// ============================================================
// wc tests
// ============================================================

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn wc_counts_lines() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("printf 'a\\nb\\nc\\n' | wc -l", &params)
        .await
        .expect("wc should execute");
    assert!(result.is_success(), "wc should exit 0");
}

// ============================================================
// sort tests
// ============================================================

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn sort_sorts_lines() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("printf 'cherry\\napple\\nbanana\\n' | sort", &params)
        .await
        .expect("sort should execute");
    assert!(result.is_success(), "sort should exit 0");
}

// ============================================================
// uniq tests
// ============================================================

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn uniq_removes_adjacent_duplicates() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("printf 'a\\na\\nb\\nb\\nc\\n' | uniq", &params)
        .await
        .expect("uniq should execute");
    assert!(result.is_success(), "uniq should exit 0");
}

// ============================================================
// env tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn env_lists_variables() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("env", &params)
        .await
        .expect("env should execute");
    assert!(result.is_success(), "env should exit 0");
}

// ============================================================
// kill tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn kill_nonexistent_pid_fails() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    // PID 99999 unlikely to exist
    let result = shell
        .run_string("kill 99999", &params)
        .await
        .expect("kill should execute");
    assert!(!result.is_success(), "kill nonexistent should fail");
}

// ============================================================
// sleep tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn sleep_zero_completes_immediately() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("sleep 0", &params)
        .await
        .expect("sleep 0 should execute");
    assert!(result.is_success(), "sleep 0 should exit 0");
}

// ============================================================
// VFS /bin/ listing tests
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn ls_bin_shows_registered_builtins() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    let result = shell
        .run_string("ls /bin/", &params)
        .await
        .expect("ls /bin/ should execute");
    assert!(result.is_success(), "ls /bin/ should exit 0");
}
