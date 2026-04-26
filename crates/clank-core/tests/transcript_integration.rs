//! Integration tests for transcript system: auto-capture, meta-command exclusion, context builtin.
//!
//! These tests share a global transcript singleton and use a Mutex to serialize
//! tests that need exclusive access to the transcript state.

use clank_core::execution::execute_command;
use std::sync::Mutex;

/// Mutex to serialize tests that mutate global transcript state.
static TEST_MUTEX: Mutex<()> = Mutex::new(());

/// Initialize global singletons exactly once per test binary.
fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
        clank_transcript::init_transcript(clank_transcript::TranscriptConfig::default());
    });
}

/// Helper: init globals, clear transcript (call under TEST_MUTEX), create shell.
async fn setup_exclusive() -> brush_core::Shell {
    init_globals();
    // Clear transcript state for isolated test
    let tx = clank_transcript::transcript();
    let mut guard = tx.write().unwrap();
    guard.clear();
    drop(guard);
    clank_core::create_shell()
        .await
        .expect("shell should create")
}

/// Helper: find a command in the transcript by exact match.
fn transcript_has_command(cmd: &str) -> bool {
    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    guard.entries().iter().any(|e| {
        if let clank_transcript::TranscriptEntry::CommandOutput(rec) = e {
            rec.command == cmd
        } else {
            false
        }
    })
}

#[tokio::test(flavor = "current_thread")]
async fn execute_command_appends_transcript_entry() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo txpt-append-test", &params)
        .await
        .expect("command should succeed");

    assert!(
        transcript_has_command("echo txpt-append-test"),
        "Expected to find 'echo txpt-append-test' in transcript"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn transcript_entry_has_correct_metadata() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo txpt-metadata-test", &params)
        .await
        .expect("command should succeed");

    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();

    let entry = guard
        .entries()
        .iter()
        .find(|e| {
            if let clank_transcript::TranscriptEntry::CommandOutput(rec) = e {
                rec.command == "echo txpt-metadata-test"
            } else {
                false
            }
        })
        .expect("should find echo txpt-metadata-test entry");

    if let clank_transcript::TranscriptEntry::CommandOutput(rec) = entry {
        assert_eq!(rec.exit_code, 0);
        assert!(rec.pid > 0, "PID should be positive");
        assert!(!rec.cwd.is_empty(), "CWD should not be empty");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn multiple_commands_all_captured() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "echo txpt-multi-1", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo txpt-multi-2", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo txpt-multi-3", &params)
        .await
        .unwrap();

    assert!(transcript_has_command("echo txpt-multi-1"));
    assert!(transcript_has_command("echo txpt-multi-2"));
    assert!(transcript_has_command("echo txpt-multi-3"));
}

#[tokio::test(flavor = "current_thread")]
async fn context_show_is_not_recorded_in_transcript() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo txpt-visible-for-show", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "context show", &params)
        .await
        .unwrap();

    assert!(
        transcript_has_command("echo txpt-visible-for-show"),
        "Regular command should be recorded"
    );
    assert!(
        !transcript_has_command("context show"),
        "context show should NOT be recorded in transcript"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn context_clear_empties_transcript() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo txpt-before-clear", &params)
        .await
        .unwrap();

    assert!(
        transcript_has_command("echo txpt-before-clear"),
        "Should have the entry before clear"
    );

    execute_command(&mut shell, "context clear", &params)
        .await
        .unwrap();

    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    assert_eq!(
        guard.len(),
        0,
        "Transcript should be empty after context clear"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn context_trim_removes_oldest_entries() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo txpt-trim-a", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo txpt-trim-b", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo txpt-trim-c", &params)
        .await
        .unwrap();

    {
        let tx = clank_transcript::transcript();
        let guard = tx.read().unwrap();
        assert_eq!(guard.len(), 3, "Should have exactly 3 entries");
    }

    execute_command(&mut shell, "context trim 2", &params)
        .await
        .unwrap();

    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    assert_eq!(guard.len(), 1, "Should have 1 entry after trim 2");

    let last = guard.entries().back().unwrap();
    if let clank_transcript::TranscriptEntry::CommandOutput(rec) = last {
        assert_eq!(rec.command, "echo txpt-trim-c");
    } else {
        panic!("Expected CommandOutput as last entry");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn context_summarize_does_not_mutate() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo txpt-summarize-check", &params)
        .await
        .unwrap();

    let count_before = {
        let tx = clank_transcript::transcript();
        let guard = tx.read().unwrap();
        guard.len()
    };

    execute_command(&mut shell, "context summarize", &params)
        .await
        .unwrap();

    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    assert_eq!(
        guard.len(),
        count_before,
        "context summarize should not change entry count"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn meta_command_exclusion_only_affects_context() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo txpt-meta-hello", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "context show", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo txpt-meta-world", &params)
        .await
        .unwrap();

    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    let commands: Vec<String> = guard
        .entries()
        .iter()
        .filter_map(|e| {
            if let clank_transcript::TranscriptEntry::CommandOutput(rec) = e {
                Some(rec.command.clone())
            } else {
                None
            }
        })
        .collect();

    assert_eq!(
        commands.len(),
        2,
        "Expected exactly 2 commands, got {:?}",
        commands
    );
    assert_eq!(commands[0], "echo txpt-meta-hello");
    assert_eq!(commands[1], "echo txpt-meta-world");
}

/// Helper: run a command with stdout redirected to a temp file, return the captured output.
///
/// Not available on wasm32: brush-core's `OpenFile::clone` panics in WASM because
/// `try_dup()` on file descriptors is unsupported. Tests using this helper are
/// gated with `#[cfg(not(target_arch = "wasm32"))]`.
#[cfg(not(target_arch = "wasm32"))]
async fn run_capturing_stdout(shell: &mut brush_core::Shell, command: &str) -> String {
    let tmp = std::env::temp_dir().join(format!("clank_test_{}", std::process::id()));
    let redirect_cmd = format!("{} > {}", command, tmp.display());
    let params = shell.default_exec_params();
    execute_command(shell, &redirect_cmd, &params)
        .await
        .expect("redirected command should succeed");
    let output = std::fs::read_to_string(&tmp).unwrap_or_default();
    let _ = std::fs::remove_file(&tmp);
    output
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn context_show_prints_entries_in_correct_format() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo show-format-test", &params)
        .await
        .unwrap();

    let output = run_capturing_stdout(&mut shell, "context show").await;
    // Should contain the command with $ prefix
    assert!(
        output.contains("$ echo show-format-test"),
        "Expected '$ echo show-format-test' in output, got: {}",
        output
    );
    // Should contain PID marker
    assert!(
        output.contains("PID:"),
        "Expected PID: in output, got: {}",
        output
    );
    // Should contain a timestamp in ISO format
    assert!(
        output.contains("T") && output.contains("Z"),
        "Expected ISO timestamp in output, got: {}",
        output
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn context_show_after_clear_prints_nothing() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo before-clear-output", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "context clear", &params)
        .await
        .unwrap();

    let output = run_capturing_stdout(&mut shell, "context show").await;
    assert!(
        output.trim().is_empty(),
        "Expected empty output after clear, got: {}",
        output
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn context_show_displays_multiple_commands() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo multi-out-1", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo multi-out-2", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo multi-out-3", &params)
        .await
        .unwrap();

    let output = run_capturing_stdout(&mut shell, "context show").await;
    assert!(
        output.contains("$ echo multi-out-1"),
        "Missing first command"
    );
    assert!(
        output.contains("$ echo multi-out-2"),
        "Missing second command"
    );
    assert!(
        output.contains("$ echo multi-out-3"),
        "Missing third command"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn context_summarize_prints_correct_stats() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo summarize-test-1", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo summarize-test-2", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo summarize-test-1", &params)
        .await
        .unwrap(); // duplicate command

    let output = run_capturing_stdout(&mut shell, "context summarize").await;
    assert!(
        output.contains("Entries: 3"),
        "Expected 3 entries, got: {}",
        output
    );
    assert!(
        output.contains("Unique commands: 2"),
        "Expected 2 unique commands, got: {}",
        output
    );
    assert!(
        output.contains("Errors: 0"),
        "Expected 0 errors, got: {}",
        output
    );
    assert!(
        output.contains("Last 5 commands:"),
        "Expected 'Last 5 commands:' section, got: {}",
        output
    );
    assert!(
        output.contains("$ echo summarize-test-1"),
        "Expected command in last 5, got: {}",
        output
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn context_trim_output_confirms_count() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo trim-out-a", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo trim-out-b", &params)
        .await
        .unwrap();
    execute_command(&mut shell, "echo trim-out-c", &params)
        .await
        .unwrap();

    let output = run_capturing_stdout(&mut shell, "context trim 2").await;
    assert!(
        output.contains("Trimmed 2 entries"),
        "Expected trim confirmation, got: {}",
        output
    );

    // Verify only the last command remains
    let show_output = run_capturing_stdout(&mut shell, "context show").await;
    assert!(
        !show_output.contains("$ echo trim-out-a"),
        "First entry should be trimmed"
    );
    assert!(
        !show_output.contains("$ echo trim-out-b"),
        "Second entry should be trimmed"
    );
    assert!(
        show_output.contains("$ echo trim-out-c"),
        "Third entry should remain"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn context_clear_output_confirms() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo clear-confirm-test", &params)
        .await
        .unwrap();

    let output = run_capturing_stdout(&mut shell, "context clear").await;
    assert!(
        output.contains("Transcript cleared"),
        "Expected clear confirmation, got: {}",
        output
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn context_summarize_shows_errors() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    execute_command(&mut shell, "echo ok-cmd", &params)
        .await
        .unwrap();
    // Run a command that fails (nonexistent command)
    let _ = execute_command(&mut shell, "false", &params).await;

    let output = run_capturing_stdout(&mut shell, "context summarize").await;
    assert!(
        output.contains("Entries: 2"),
        "Expected 2 entries, got: {}",
        output
    );
    assert!(
        output.contains("Errors: 1"),
        "Expected 1 error, got: {}",
        output
    );
}

/// Verify that `create_options()` includes ALL custom builtins.
///
/// This catches the bug where `register_builtins()` (used by `create_shell()`)
/// had a builtin registered but `create_options()` (used by the interactive shell)
/// was missing it.
#[test]
fn create_options_includes_all_custom_builtins() {
    let opts = clank_core::shell::create_options(false);
    let expected = &["clank", "ps", "cat", "ls", "cd", "pwd", "context"];
    for name in expected {
        assert!(
            opts.builtins.contains_key(*name),
            "create_options() is missing builtin '{}' — interactive shell won't recognize it",
            name
        );
    }
}
