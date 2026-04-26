//! Integration tests for the authorization system.
//!
//! These tests verify end-to-end authorization flows as experienced by users:
//! - Auth initialization (including the interactive shell path)
//! - Policy resolution → gate decision → exit code
//! - Agent context denial (no prompting, no stdin blocking)
//! - Session approvals
//! - Secret store → variable expansion → transcript redaction
//! - Pipeline authorization
//! - Denial produces visible stderr feedback
//! - Transcript records auth events correctly

use clank_core::execution::execute_command;
use std::sync::Mutex;

/// Mutex to serialize tests that mutate global auth/process state.
static TEST_MUTEX: Mutex<()> = Mutex::new(());

/// Initialize global singletons exactly once per test binary.
fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
        clank_transcript::init_transcript(clank_transcript::TranscriptConfig::default());
        clank_auth::init_auth();
    });
}

/// Helper: init globals, reset auth state, clear transcript, create shell.
async fn setup_exclusive() -> brush_core::Shell {
    init_globals();
    clank_auth::reset_auth_for_testing();
    clank_auth::init_auth();
    let tx = clank_transcript::transcript();
    let mut guard = tx.write().unwrap();
    guard.clear();
    drop(guard);
    clank_core::create_shell()
        .await
        .expect("shell should create")
}

// ============================================================
// Auth initialization
// ============================================================

#[test]
fn init_auth_for_shell_makes_auth_available() {
    let _lock = TEST_MUTEX.lock().unwrap();
    clank_auth::reset_auth_for_testing();
    assert!(clank_auth::try_auth().is_none());

    clank_core::shell::init_auth_for_shell();

    assert!(clank_auth::try_auth().is_some());
    clank_auth::reset_auth_for_testing();
}

#[test]
fn init_auth_for_shell_is_idempotent() {
    let _lock = TEST_MUTEX.lock().unwrap();
    clank_auth::reset_auth_for_testing();

    clank_core::shell::init_auth_for_shell();
    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard.secrets.set("KEY".to_string(), "val".to_string());
    }

    // Second call must not reset state
    clank_core::shell::init_auth_for_shell();

    {
        let auth = clank_auth::auth_state();
        let guard = auth.read().unwrap();
        assert_eq!(guard.secrets.get("KEY"), Some("val"));
    }
    clank_auth::reset_auth_for_testing();
}

#[tokio::test(flavor = "current_thread")]
async fn auth_gate_is_noop_when_auth_not_initialized() {
    // Simulates what happened when the interactive shell forgot to call init_auth.
    // Commands must still execute (no panic, no block).
    let _lock = TEST_MUTEX.lock().unwrap();
    init_globals();
    clank_auth::reset_auth_for_testing();
    // Do NOT call init_auth — auth is None.

    let mut shell = clank_core::create_shell()
        .await
        .expect("shell should create");
    let params = shell.default_exec_params();

    // A command that would normally be SudoOnly should still run when auth is off.
    let result = execute_command(&mut shell, "echo hello", &params)
        .await
        .expect("should not panic");
    assert_eq!(u8::from(result.exit_code), 0);

    // Re-init for other tests
    clank_auth::init_auth();
}

// ============================================================
// Allow policy — commands that should execute without prompting
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn allow_policy_executes_without_prompt() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let result = execute_command(&mut shell, "echo hello", &params)
        .await
        .expect("command should succeed");
    assert_eq!(u8::from(result.exit_code), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn read_command_allows_without_prompt() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let result = execute_command(&mut shell, "ls /home", &params)
        .await
        .expect("command should succeed");
    // ls may fail if /home doesn't exist, but auth shouldn't block it
    assert_ne!(u8::from(result.exit_code), 5);
}

#[tokio::test(flavor = "current_thread")]
#[cfg(not(target_arch = "wasm32"))]
async fn write_to_tmp_is_allow() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let result = execute_command(&mut shell, "echo test > /tmp/clank-test-auth.txt", &params)
        .await
        .expect("command should succeed");
    assert_ne!(
        u8::from(result.exit_code),
        5,
        "write to /tmp should be Allow"
    );

    // Clean up
    let _ = std::fs::remove_file("/tmp/clank-test-auth.txt");
}

// ============================================================
// SudoOnly — commands denied without sudo prefix
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn sudo_only_without_sudo_returns_exit_5() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let result = execute_command(&mut shell, "rm -rf /nonexistent", &params)
        .await
        .expect("command should return result");
    assert_eq!(u8::from(result.exit_code), 5);
}

#[tokio::test(flavor = "current_thread")]
async fn source_without_sudo_returns_exit_5() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let result = execute_command(&mut shell, "source script.sh", &params)
        .await
        .expect("command should return result");
    assert_eq!(u8::from(result.exit_code), 5);
}

#[tokio::test(flavor = "current_thread")]
async fn dot_source_without_sudo_returns_exit_5() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let result = execute_command(&mut shell, ". script.sh", &params)
        .await
        .expect("command should return result");
    assert_eq!(u8::from(result.exit_code), 5);
}

#[tokio::test(flavor = "current_thread")]
async fn exec_without_sudo_is_denied() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let result = execute_command(&mut shell, "exec bash", &params)
        .await
        .expect("command should return result");
    assert_eq!(u8::from(result.exit_code), 5);
}

// ============================================================
// Sudo prefix grants access
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn sudo_prefix_allows_sudo_only_command() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // sudo echo — sudo on Allow-tier command, should pass
    let result = execute_command(&mut shell, "sudo echo hello", &params)
        .await
        .expect("command should succeed");
    assert_eq!(u8::from(result.exit_code), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn sudo_overrides_confirm_tier() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // sudo rm file.txt — rm alone is Confirm, sudo overrides
    let result = execute_command(&mut shell, "sudo rm /nonexistent-file-xyz", &params)
        .await
        .expect("command should succeed");
    // rm will fail (file doesn't exist) but should NOT be auth-denied
    assert_ne!(
        u8::from(result.exit_code),
        5,
        "sudo should override Confirm tier"
    );
}

// ============================================================
// Agent context — auto-deny without prompting or blocking
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn agent_cannot_sudo() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    clank_auth::set_agent_context(true);

    // Agent's sudo is ignored, SudoOnly → auto-denied
    let result = execute_command(&mut shell, "sudo rm -rf /nonexistent", &params)
        .await
        .expect("command should return result");
    assert_eq!(u8::from(result.exit_code), 5, "Agent sudo should be denied");

    clank_auth::set_agent_context(false);
}

#[tokio::test(flavor = "current_thread")]
async fn agent_confirm_tier_auto_denied() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    clank_auth::set_agent_context(true);

    // curl resolves to Confirm — agents auto-denied, no stdin prompt
    let result = execute_command(&mut shell, "curl https://api.example.com", &params)
        .await
        .expect("command should return result");
    assert_eq!(
        u8::from(result.exit_code),
        5,
        "Agent confirm should be auto-denied"
    );

    clank_auth::set_agent_context(false);
}

#[tokio::test(flavor = "current_thread")]
async fn agent_allow_tier_still_works() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    clank_auth::set_agent_context(true);

    // echo is Allow — should work even in agent context
    let result = execute_command(&mut shell, "echo agent-test", &params)
        .await
        .expect("command should succeed");
    assert_eq!(u8::from(result.exit_code), 0);

    clank_auth::set_agent_context(false);
}

#[tokio::test(flavor = "current_thread")]
async fn agent_sudo_only_without_sudo_also_denied() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    clank_auth::set_agent_context(true);

    // source without sudo — SudoOnly, agent can't sudo
    let result = execute_command(&mut shell, "source script.sh", &params)
        .await
        .expect("command should return result");
    assert_eq!(u8::from(result.exit_code), 5);

    clank_auth::set_agent_context(false);
}

// ============================================================
// Session approvals
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn session_approvals_persist_across_commands() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // Manually set session approval for Confirm tier
    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard
            .session_approvals
            .insert(clank_auth::AuthorizationPolicy::Confirm);
    }

    // curl is Confirm, but session-approved → proceeds
    let result = execute_command(&mut shell, "curl https://example.com", &params)
        .await
        .expect("command should execute");
    assert_ne!(
        u8::from(result.exit_code),
        5,
        "Session-approved Confirm should not be denied"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn session_approval_does_not_affect_sudo_only() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // Approve Confirm tier — should NOT grant SudoOnly access
    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard
            .session_approvals
            .insert(clank_auth::AuthorizationPolicy::Confirm);
    }

    let result = execute_command(&mut shell, "source script.sh", &params)
        .await
        .expect("command should return result");
    assert_eq!(
        u8::from(result.exit_code),
        5,
        "Confirm approval should not grant SudoOnly access"
    );
}

// ============================================================
// Transcript recording
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn auth_denied_recorded_in_transcript() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let _ = execute_command(&mut shell, "rm -rf /nonexistent", &params).await;

    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    let has_auth_message = guard.entries().iter().any(|e| {
        if let clank_transcript::TranscriptEntry::SystemMessage(rec) = e {
            rec.message.contains("Authorization") && rec.message.contains("denied")
        } else {
            false
        }
    });
    assert!(has_auth_message, "Denial should be recorded in transcript");
}

#[tokio::test(flavor = "current_thread")]
async fn auth_denied_for_agent_recorded_in_transcript() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    clank_auth::set_agent_context(true);
    let _ = execute_command(&mut shell, "curl https://example.com", &params).await;
    clank_auth::set_agent_context(false);

    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    let has_auth_message = guard.entries().iter().any(|e| {
        if let clank_transcript::TranscriptEntry::SystemMessage(rec) = e {
            rec.message.contains("Authorization") && rec.message.contains("denied")
        } else {
            false
        }
    });
    assert!(
        has_auth_message,
        "Agent denial should be recorded in transcript"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn allowed_command_recorded_in_transcript_as_output() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    let _ = execute_command(&mut shell, "echo transcript-test", &params).await;

    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    let has_cmd = guard.entries().iter().any(|e| {
        if let clank_transcript::TranscriptEntry::CommandOutput(rec) = e {
            rec.command.contains("echo transcript-test")
        } else {
            false
        }
    });
    assert!(has_cmd, "Executed command should appear in transcript");
}

// ============================================================
// Secret store and variable expansion
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn secret_variable_expands_in_command() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // Store a secret
    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard
            .secrets
            .set("TEST_SECRET".to_string(), "s3cret-val".to_string());
    }

    // echo $TEST_SECRET — expand_secrets replaces with real value
    let result = execute_command(&mut shell, "echo $TEST_SECRET", &params)
        .await
        .expect("command should succeed");
    assert_eq!(
        u8::from(result.exit_code),
        0,
        "secret expansion should work"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn secret_variable_not_in_transcript_command_text() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard
            .secrets
            .set("MY_TOKEN".to_string(), "tok-abc123".to_string());
    }

    let _ = execute_command(&mut shell, "echo $MY_TOKEN", &params).await;

    // Transcript should contain "echo $MY_TOKEN", never "tok-abc123"
    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    for entry in guard.entries() {
        if let clank_transcript::TranscriptEntry::CommandOutput(rec) = entry {
            assert!(
                !rec.command.contains("tok-abc123"),
                "Secret value must not appear in transcript command text, got: {}",
                rec.command
            );
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn regular_env_shadows_secret() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // Set same key in both regular env and secret store
    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard
            .secrets
            .set("SHADOW_VAR".to_string(), "secret-value".to_string());
    }
    shell
        .env
        .update_or_add(
            "SHADOW_VAR",
            brush_core::variables::ShellValueLiteral::Scalar("regular-value".to_string()),
            |_| Ok(()),
            brush_core::env::EnvironmentLookup::Anywhere,
            brush_core::env::EnvironmentScope::Global,
        )
        .unwrap();

    // expand_secrets should NOT expand because regular env takes precedence
    // The shell will expand $SHADOW_VAR to "regular-value" itself
    let result = execute_command(&mut shell, "echo $SHADOW_VAR", &params)
        .await
        .expect("command should succeed");
    assert_eq!(u8::from(result.exit_code), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn export_secret_command_redacted_in_transcript() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // Run export --secret through the shell
    let result = execute_command(&mut shell, "export --secret TKEY=supersecret", &params)
        .await
        .expect("command should succeed");
    assert_eq!(u8::from(result.exit_code), 0);

    // Verify secret was stored
    {
        let auth = clank_auth::auth_state();
        let guard = auth.read().unwrap();
        assert_eq!(guard.secrets.get("TKEY"), Some("supersecret"));
    }

    // Verify transcript doesn't contain the raw value
    let tx = clank_transcript::transcript();
    let guard = tx.read().unwrap();
    for entry in guard.entries() {
        if let clank_transcript::TranscriptEntry::CommandOutput(rec) = entry {
            assert!(
                !rec.command.contains("supersecret"),
                "Secret value leaked into transcript: {}",
                rec.command
            );
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn unset_removes_secret() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // Store a secret
    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard
            .secrets
            .set("DEL_KEY".to_string(), "del-val".to_string());
    }

    // unset should remove from secret map
    let result = execute_command(&mut shell, "unset DEL_KEY", &params)
        .await
        .expect("command should succeed");
    assert_eq!(u8::from(result.exit_code), 0);

    {
        let auth = clank_auth::auth_state();
        let guard = auth.read().unwrap();
        assert_eq!(
            guard.secrets.get("DEL_KEY"),
            None,
            "secret should be removed after unset"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn braced_secret_expansion_works() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard
            .secrets
            .set("BRACE_KEY".to_string(), "braced-val".to_string());
    }

    // ${BRACE_KEY} form should also expand
    let result = execute_command(&mut shell, "echo ${BRACE_KEY}", &params)
        .await
        .expect("command should succeed");
    assert_eq!(u8::from(result.exit_code), 0);
}

// ============================================================
// Pipeline authorization
// ============================================================

#[tokio::test(flavor = "current_thread")]
async fn pipeline_with_allow_commands_executes() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // echo | cat — both Allow
    let result = execute_command(&mut shell, "echo pipeline-test | cat", &params)
        .await
        .expect("command should succeed");
    assert_ne!(
        u8::from(result.exit_code),
        5,
        "Allow | Allow pipeline should not be denied"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn pipeline_with_sudo_only_segment_denied() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // echo hello | source — source is SudoOnly, pipeline denied
    let result = execute_command(&mut shell, "echo hello | source script.sh", &params)
        .await
        .expect("command should return result");
    // Pipeline takes highest policy — SudoOnly → denied
    assert_eq!(
        u8::from(result.exit_code),
        5,
        "Pipeline with SudoOnly segment should be denied"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn pipeline_with_sudo_prefix_and_sudo_only_segment() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // sudo echo hello | cat — sudo prefix on pipeline, all segments Allow-equivalent
    let result = execute_command(&mut shell, "sudo echo hello | cat", &params)
        .await
        .expect("command should succeed");
    assert_ne!(
        u8::from(result.exit_code),
        5,
        "sudo pipeline should be allowed"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn agent_denied_on_pipeline_with_confirm_segment() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    clank_auth::set_agent_context(true);

    // echo hello | curl — curl is Confirm, agent auto-denied
    let result = execute_command(&mut shell, "echo hello | curl https://example.com", &params)
        .await
        .expect("command should return result");
    assert_eq!(
        u8::from(result.exit_code),
        5,
        "Agent pipeline with Confirm segment should be denied"
    );

    clank_auth::set_agent_context(false);
}

#[tokio::test(flavor = "current_thread")]
async fn pipeline_session_approval_works() {
    let _lock = TEST_MUTEX.lock().unwrap();
    let mut shell = setup_exclusive().await;
    let params = shell.default_exec_params();

    // Pre-approve Confirm tier
    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard
            .session_approvals
            .insert(clank_auth::AuthorizationPolicy::Confirm);
    }

    // echo | curl — curl is Confirm but session-approved
    let result = execute_command(&mut shell, "echo test | curl https://example.com", &params)
        .await
        .expect("command should execute");
    assert_ne!(
        u8::from(result.exit_code),
        5,
        "Session-approved pipeline should not be denied"
    );
}

// ============================================================
// Policy resolution (unit-level, no shell needed)
// ============================================================

#[test]
fn policy_resolution_comprehensive() {
    let engine = clank_auth::PolicyEngine::new();

    // Allow tier
    assert_eq!(
        engine.resolve("echo hello"),
        clank_auth::AuthorizationPolicy::Allow
    );
    assert_eq!(
        engine.resolve("cat /etc/passwd"),
        clank_auth::AuthorizationPolicy::Allow
    );
    assert_eq!(
        engine.resolve("ls /home"),
        clank_auth::AuthorizationPolicy::Allow
    );
    assert_eq!(
        engine.resolve("export FOO=bar"),
        clank_auth::AuthorizationPolicy::Allow
    );

    // Confirm tier
    assert_eq!(
        engine.resolve("curl https://api.example.com"),
        clank_auth::AuthorizationPolicy::Confirm
    );
    assert_eq!(
        engine.resolve("wget https://example.com"),
        clank_auth::AuthorizationPolicy::Confirm
    );
    assert_eq!(
        engine.resolve("rm file.txt"),
        clank_auth::AuthorizationPolicy::Confirm
    );
    assert_eq!(
        engine.resolve("agent run task"),
        clank_auth::AuthorizationPolicy::Confirm
    );
    assert_eq!(
        engine.resolve("/usr/lib/agents/bin/foo"),
        clank_auth::AuthorizationPolicy::Confirm
    );

    // SudoOnly tier
    assert_eq!(
        engine.resolve("rm -rf /"),
        clank_auth::AuthorizationPolicy::SudoOnly
    );
    assert_eq!(
        engine.resolve("rm -r dir"),
        clank_auth::AuthorizationPolicy::SudoOnly
    );
    assert_eq!(
        engine.resolve("source script.sh"),
        clank_auth::AuthorizationPolicy::SudoOnly
    );
    assert_eq!(
        engine.resolve(". script.sh"),
        clank_auth::AuthorizationPolicy::SudoOnly
    );
    assert_eq!(
        engine.resolve("exec bash"),
        clank_auth::AuthorizationPolicy::SudoOnly
    );
}

#[test]
fn policy_write_target_detection() {
    let engine = clank_auth::PolicyEngine::new();

    // Write to /tmp → Allow
    assert_eq!(
        engine.resolve("echo test > /tmp/out.txt"),
        clank_auth::AuthorizationPolicy::Allow
    );

    // Write to home → Confirm
    assert_eq!(
        engine.resolve("echo test > ~/notes.txt"),
        clank_auth::AuthorizationPolicy::Confirm
    );
    assert_eq!(
        engine.resolve("echo test > /home/user/file"),
        clank_auth::AuthorizationPolicy::Confirm
    );

    // Write to system dirs → SudoOnly
    assert_eq!(
        engine.resolve("echo test > /etc/config"),
        clank_auth::AuthorizationPolicy::SudoOnly
    );
    assert_eq!(
        engine.resolve("echo test > /usr/local/bin/script"),
        clank_auth::AuthorizationPolicy::SudoOnly
    );
}

#[test]
fn policy_tmp_edge_cases() {
    let engine = clank_auth::PolicyEngine::new();

    // /tmp/ prefix → Allow
    assert_eq!(
        engine.resolve("echo x > /tmp/file"),
        clank_auth::AuthorizationPolicy::Allow
    );

    // /tmpevil should NOT be Allow (not /tmp or /tmp/)
    assert_ne!(
        engine.resolve("echo x > /tmpevil"),
        clank_auth::AuthorizationPolicy::Allow,
        "/tmpevil should not be treated as /tmp"
    );
}

#[test]
fn strip_sudo_prefix_cases() {
    assert_eq!(
        clank_auth::strip_sudo_prefix("sudo rm -rf /"),
        (true, "rm -rf /")
    );
    assert_eq!(clank_auth::strip_sudo_prefix("sudo"), (true, ""));
    assert_eq!(
        clank_auth::strip_sudo_prefix("echo hello"),
        (false, "echo hello")
    );
    assert_eq!(clank_auth::strip_sudo_prefix("sudoku"), (false, "sudoku"));
}

// ============================================================
// Redaction filter on transcript
// ============================================================

#[test]
fn redaction_filter_scrubs_secret_values() {
    use clank_transcript::RedactionFilter;
    let _lock = TEST_MUTEX.lock().unwrap();
    clank_auth::reset_auth_for_testing();
    clank_auth::init_auth();

    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard.secrets.set("TOKEN".to_string(), "abc123".to_string());
    }

    let filter = clank_auth::SecretRedactionFilter;
    assert_eq!(
        filter.filter("my token is abc123"),
        "my token is [REDACTED:secret:TOKEN]"
    );

    clank_auth::reset_auth_for_testing();
}

#[test]
fn redaction_filter_longest_match_first() {
    use clank_transcript::RedactionFilter;
    let _lock = TEST_MUTEX.lock().unwrap();
    clank_auth::reset_auth_for_testing();
    clank_auth::init_auth();

    {
        let auth = clank_auth::auth_state();
        let mut guard = auth.write().unwrap();
        guard.secrets.set("SHORT".to_string(), "sk-1".to_string());
        guard.secrets.set("LONG".to_string(), "sk-1234".to_string());
    }

    let filter = clank_auth::SecretRedactionFilter;
    let result = filter.filter("value is sk-1234");
    assert_eq!(result, "value is [REDACTED:secret:LONG]");

    clank_auth::reset_auth_for_testing();
}

#[test]
fn redaction_filter_without_auth_passes_through() {
    use clank_transcript::RedactionFilter;
    let _lock = TEST_MUTEX.lock().unwrap();
    clank_auth::reset_auth_for_testing();

    let filter = clank_auth::SecretRedactionFilter;
    assert_eq!(filter.filter("content"), "content");

    // Re-init for other tests
    clank_auth::init_auth();
}
