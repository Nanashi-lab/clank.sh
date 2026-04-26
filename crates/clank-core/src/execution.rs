use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use brush_core::Shell;
use clank_auth::{AuthorizationPolicy, ConfirmationPrompt, ConfirmationResult};
use clank_process::{ExitCode, Pid, ProcessEntry, ProcessKind, ProcessState};

/// Flag for exec semantics -- when set, the shell main loop exits after the command completes.
pub static EXEC_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Request exec semantics (shell exits after current command).
pub fn request_exec() {
    EXEC_REQUESTED.store(true, Ordering::SeqCst);
}

/// Check if exec has been requested.
pub fn is_exec_requested() -> bool {
    EXEC_REQUESTED.load(Ordering::SeqCst)
}

/// Minimal fallback list for builtin detection when ManifestRegistry is not yet initialized.
/// This is only used during early shell init before register_manifests() is called.
const FALLBACK_BUILTINS: &[&str] = &[
    "echo", "cd", "export", "source", ".", "unset", "exec", "exit", "pwd", "read", "alias", "type",
    "true", "false", "test", "[", "set", "eval",
];

/// Check if a command is a known builtin.
///
/// Primary: queries ManifestRegistry. Fallback: uses a minimal hardcoded list
/// during early init when the registry is not yet available.
fn is_known_builtin(name: &str) -> bool {
    if let Some(reg) = clank_manifest::try_registry() {
        let guard = reg.read().unwrap_or_else(|p| p.into_inner());
        guard.contains(name)
    } else {
        FALLBACK_BUILTINS.contains(&name)
    }
}

/// Check if a command string contains --help or -h flag.
///
/// This is a simple token check -- it doesn't handle quoted args,
/// but that's fine for the help intercept (who quotes --help?).
fn has_help_flag(command: &str) -> bool {
    command
        .split_whitespace()
        .any(|token| token == "--help" || token == "-h")
}

/// Resolve help text for a command by looking up its manifest.
///
/// For subcommands (e.g., "context show --help"), resolves the subcommand
/// manifest and generates help for that specific subcommand.
/// Returns None if no manifest is found (let the command handle --help itself).
fn resolve_help(command: &str) -> Option<String> {
    let reg = clank_manifest::try_registry()?;
    let guard = reg.read().unwrap_or_else(|p| p.into_inner());

    let tokens: Vec<&str> = command
        .split_whitespace()
        .filter(|t| *t != "--help" && *t != "-h")
        .collect();

    let cmd_name = tokens.first()?;

    // Try subcommand resolution: if second token exists, check for subcommand manifest
    if tokens.len() >= 2 {
        let sub_name = tokens[1];
        if let Some(sub_manifest) = guard.get_subcommand(cmd_name, sub_name) {
            return Some(clank_manifest::generate_help(sub_manifest));
        }
    }

    // Fall back to top-level command manifest
    let manifest = guard.get(cmd_name)?;
    Some(clank_manifest::generate_help(manifest))
}

/// Shell-escape a string for use in `echo "..."`.
///
/// Escapes double quotes, backslashes, backticks, and dollar signs.
fn shell_quote(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`");
    format!("\"{escaped}\"")
}

/// Check if a command is a meta-command that should NOT be recorded in the transcript.
/// Only `context` subcommands are excluded per CONTEXT.md decision.
fn is_meta_command(command: &str) -> bool {
    first_token(command) == "context"
}

/// Extract the first token (command name) from a command string.
fn first_token(command: &str) -> &str {
    command.split_whitespace().next().unwrap_or("")
}

/// Determine ProcessKind based on command name.
fn kind_for_command(name: &str) -> ProcessKind {
    if is_known_builtin(name) {
        ProcessKind::Builtin {
            name: name.to_string(),
        }
    } else {
        ProcessKind::External {
            path: name.to_string(),
        }
    }
}

/// Emit an audit log event to the VFS shell.log buffer.
///
/// Redacts secret values from the payload before writing, so that
/// /var/log/shell.log never contains secret values.
fn emit_log_event(event_type: &str, pid: u32, payload: serde_json::Value) {
    if let Some(vfs) = clank_vfs::try_vfs() {
        // Redact secret values from the payload
        let redacted_payload = if let Some(auth) = clank_auth::try_auth() {
            let guard = auth.read().unwrap_or_else(|p| p.into_inner());
            let payload_str = payload.to_string();
            let redacted_str = guard.secrets.redact(&payload_str);
            serde_json::from_str(&redacted_str).unwrap_or(payload)
        } else {
            payload
        };

        vfs.log_event(
            "shell",
            clank_vfs::LogEvent {
                ts: chrono::Utc::now().to_rfc3339(),
                pid,
                ppid: 1,
                event: event_type.to_string(),
                payload: redacted_payload,
            },
        );
    }
}

/// Record an authorization decision in the transcript as a SystemMessage.
///
/// Format: [Authorization: {policy_name} for '{command}'] [User: {approved|denied|approved-all}]
fn record_auth_event(policy: AuthorizationPolicy, result: &ConfirmationResult, command: &str) {
    let policy_name = clank_auth::confirmation::format_policy_name(&policy);
    let outcome = match result {
        ConfirmationResult::Approved => "approved",
        ConfirmationResult::ApprovedAll => "approved-all",
        ConfirmationResult::Denied => "denied",
    };

    let message = format!(
        "[Authorization: {} for '{}'] [User: {}]",
        policy_name, command, outcome
    );

    if let Some(tx) = clank_transcript::try_transcript() {
        let mut t = tx.write().unwrap_or_else(|p| p.into_inner());
        t.append(clank_transcript::TranscriptEntry::SystemMessage(
            clank_transcript::SystemRecord {
                timestamp: chrono::Utc::now(),
                message,
            },
        ));
    }
}

/// Pre-expand secret variable references in a command string.
///
/// Scans for `$VARNAME` and `${VARNAME}` patterns. For each match, checks
/// if the variable is NOT in regular env but IS in the secret map, and
/// replaces the reference with the secret value. Regular env takes precedence
/// per the locked decision: "regular env first, then secret map."
fn expand_secrets(command: &str, shell: &brush_core::Shell) -> String {
    let auth = match clank_auth::try_auth() {
        Some(a) => a,
        None => return command.to_string(),
    };
    let guard = auth.read().unwrap_or_else(|p| p.into_inner());
    if guard.secrets.count() == 0 {
        return command.to_string();
    }

    let mut result = command.to_string();

    // Collect secret names to check
    let secret_names: Vec<String> = guard
        .secrets
        .secret_names()
        .map(|s| s.to_string())
        .collect();

    for name in &secret_names {
        // Only expand if NOT in regular env (regular env takes precedence)
        let in_regular_env = shell.env.get(name).is_some();

        if in_regular_env {
            continue;
        }

        if let Some(value) = guard.secrets.get(name) {
            // Replace ${NAME} form first (more specific), then $NAME
            let braced = format!("${{{name}}}");
            let dollar = format!("${name}");
            result = result.replace(&braced, value);
            result = result.replace(&dollar, value);
        }
    }

    result
}

/// Check if a command string is a simple pipeline (contains ` | ` but no chain operators).
/// For Phase 2, we only model pipeline PIDs for simple pipelines without chains.
/// Compound commands (chains with pipelines) get a single PID; brush-core handles the parsing.
fn is_pipeline(command: &str) -> bool {
    // Only treat as pipeline if it has ` | ` and no chain operators at the top level.
    // This avoids misidentifying "echo hello | cat; ps" as a single pipeline.
    if !command.contains(" | ") {
        return false;
    }
    // Exclude commands with chain operators (they're compound commands, not simple pipelines)
    !command.contains(" && ") && !command.contains(" || ") && !command.contains(';')
}

/// Split a pipeline command into segments on ` | `.
fn pipeline_segments(command: &str) -> Vec<&str> {
    command.split(" | ").collect()
}

/// Execute a command through the synthetic process model.
///
/// Allocates a PID, inserts a Running entry, calls shell.run_string(),
/// transitions to Zombie with the correct exit code.
/// For pipelines (commands containing unquoted `|`), delegates to execute_pipeline().
/// Emits audit events to /var/log/shell.log via the VFS.
pub async fn execute_command(
    shell: &mut Shell,
    command: &str,
    params: &brush_core::ExecutionParameters,
) -> Result<brush_core::ExecutionResult, anyhow::Error> {
    let cmd_start = Instant::now();

    let trimmed = command.trim();
    let is_background = trimmed.ends_with('&');
    if is_background {
        let bg_command = trimmed.trim_end_matches('&').trim();
        let cmd_name = first_token(bg_command);
        let kind = kind_for_command(cmd_name);

        let pid = {
            let table = clank_process::process_table();
            let mut guard = table.write().await;
            let pid = guard.allocate_pid();
            guard.insert(ProcessEntry {
                pid,
                ppid: Pid(1),
                state: ProcessState::Running,
                command: trimmed.to_string(),
                start_time: Instant::now(),
                exit_code: None,
                kind,
            });
            pid
        };

        emit_log_event(
            "exec",
            pid.0,
            serde_json::json!({ "cmd": bg_command, "background": true }),
        );

        // Background commands return immediately and are completed by fg/wait/kill job-control operations.
        if !is_meta_command(bg_command)
            && let Some(tx) = clank_transcript::try_transcript()
        {
            let mut t = tx.write().unwrap_or_else(|p| p.into_inner());
            t.append(clank_transcript::TranscriptEntry::CommandOutput(
                clank_transcript::CommandRecord {
                    timestamp: chrono::Utc::now(),
                    pid: pid.0,
                    cwd: std::env::current_dir()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|_| "?".to_string()),
                    command: trimmed.to_string(),
                    stdout: String::new(),
                    stderr: String::new(),
                    exit_code: 0,
                    duration: cmd_start.elapsed(),
                },
            ));
        }

        return Ok(brush_core::ExecutionResult::success());
    }

    // Check for pipeline
    if is_pipeline(command) {
        return execute_pipeline(shell, command, params).await;
    }

    // --- Sudo prefix detection ---
    let (is_sudo, effective_command) = clank_auth::strip_sudo_prefix(command);

    let cmd_name = first_token(effective_command);

    // Check for exec semantics AFTER sudo stripping
    // "sudo exec bash" -> is_sudo=true, effective="exec bash"
    if cmd_name == "exec" {
        // Exec is SudoOnly -- authorization gate must run first
        // Fall through to normal flow; exec will be handled after auth gate
    }

    let kind = kind_for_command(cmd_name);

    // Pre-expand secret variable references before passing to shell
    let expanded_command = expand_secrets(effective_command, shell);
    let run_command = expanded_command.as_str();

    // Allocate PID and insert Running entry
    let pid = {
        let table = clank_process::process_table();
        let mut guard = table.write().await;
        let pid = guard.allocate_pid();
        guard.insert(ProcessEntry {
            pid,
            ppid: Pid(1),
            state: ProcessState::Running,
            command: command.to_string(),
            start_time: Instant::now(),
            exit_code: None,
            kind,
        });
        pid
    }; // Lock released

    // Set current PID for /proc/self resolution
    if let Some(vfs) = clank_vfs::try_vfs() {
        vfs.set_current_pid(pid.0);
    }

    // --- --help interception (before auth gate) ---
    if has_help_flag(effective_command)
        && let Some(help_text) = resolve_help(effective_command)
    {
        // Write help to stdout via shell
        let help_cmd = format!("echo {}", shell_quote(&help_text));
        let _ = shell.run_string(&help_cmd, params).await;

        // Transition process to Zombie with exit 0
        {
            let table = clank_process::process_table();
            let mut guard = table.write().await;
            guard.transition_to_zombie(pid, ExitCode::Success);
        }

        return Ok(brush_core::ExecutionResult::success());
    }
    // No manifest found -- fall through to normal dispatch (command handles --help itself)

    if cmd_name == "prompt-user" {
        let table = clank_process::process_table();
        let mut guard = table.write().await;
        if let Some(entry) = guard.get_mut(pid) {
            entry.state = ProcessState::Pending;
        }
    }

    // --- Authorization gate ---
    if cmd_name != "prompt-user"
        && let Some(auth) = clank_auth::try_auth()
    {
        // Manifest + heuristic policy resolution: check ManifestRegistry for base policy,
        // then take the higher of manifest and heuristic policies. This ensures
        // argument-aware heuristics (e.g., rm -rf -> SudoOnly) can escalate
        // beyond the manifest's command-level policy.
        let manifest_policy = {
            if let Some(reg) = clank_manifest::try_registry() {
                let guard = reg.read().unwrap_or_else(|p| p.into_inner());
                guard.get(cmd_name).map(|m| m.authorization_policy)
            } else {
                None
            }
        }; // ManifestRegistry lock released

        let (policy, is_agent) = {
            let guard = auth.read().unwrap_or_else(|p| p.into_inner());
            let heuristic_policy = guard.policy_engine.resolve(effective_command);
            let policy = match manifest_policy {
                Some(mp) => higher_policy(mp, heuristic_policy),
                None => heuristic_policy,
            };
            (policy, guard.is_agent_context)
        };

        // AUTH-05: Agents CANNOT sudo. When an AI chain hits sudo-only,
        // the chain pauses (P state), surfaces confirmation to human.
        let effective_sudo = if is_agent { false } else { is_sudo };

        let auth_result = match policy {
            AuthorizationPolicy::Allow => None,                     // proceed
            AuthorizationPolicy::Confirm if effective_sudo => None, // sudo overrides confirm (human only)
            AuthorizationPolicy::Confirm if is_agent => {
                // AUTH-05: Agents cannot interactively confirm — auto-deny.
                // Agent orchestration layer (Phase 8) handles surfacing to human.
                Some((policy, ConfirmationResult::Denied))
            }
            AuthorizationPolicy::Confirm => {
                // Check session approvals
                let already_approved = {
                    let guard = auth.read().unwrap_or_else(|p| p.into_inner());
                    guard
                        .session_approvals
                        .contains(&AuthorizationPolicy::Confirm)
                };
                if already_approved {
                    None // already approved for session
                } else {
                    // Transition to Pending
                    {
                        let table = clank_process::process_table();
                        let mut guard = table.write().await;
                        if let Some(entry) = guard.get_mut(pid) {
                            entry.state = ProcessState::Pending;
                        }
                    }

                    let prompt = ConfirmationPrompt {
                        command: effective_command.to_string(),
                        policy,
                        pid: pid.0,
                    };
                    let result = prompt.display_and_wait();

                    Some((policy, result))
                }
            }
            AuthorizationPolicy::SudoOnly if effective_sudo => None, // sudo grants access (human only)
            AuthorizationPolicy::SudoOnly if is_agent => {
                // AUTH-05: Agents cannot sudo — auto-deny.
                Some((policy, ConfirmationResult::Denied))
            }
            AuthorizationPolicy::SudoOnly => {
                // Human without sudo -- deny immediately, no prompt
                Some((policy, ConfirmationResult::Denied))
            }
        };

        if let Some((policy, result)) = auth_result {
            // Record authorization event in transcript
            record_auth_event(policy, &result, effective_command);

            match result {
                ConfirmationResult::Denied => {
                    // Transition to Zombie with AuthDenied
                    {
                        let table = clank_process::process_table();
                        let mut guard = table.write().await;
                        guard.transition_to_zombie(pid, ExitCode::AuthDenied);
                    }
                    let policy_name = clank_auth::confirmation::format_policy_name(&policy);
                    eprintln!(
                        "clank: authorization denied: `{}` (policy: {})",
                        effective_command, policy_name
                    );
                    emit_log_event(
                        "auth_denied",
                        pid.0,
                        serde_json::json!({
                            "cmd": effective_command,
                            "policy": format!("{:?}", policy)
                        }),
                    );
                    return Ok(brush_core::ExecutionResult::new(5));
                }
                ConfirmationResult::ApprovedAll => {
                    {
                        let mut guard = auth.write().unwrap_or_else(|p| p.into_inner());
                        guard.session_approvals.insert(policy);
                    } // auth guard dropped before await
                    // Transition back to Running
                    {
                        let table = clank_process::process_table();
                        let mut tg = table.write().await;
                        if let Some(entry) = tg.get_mut(pid) {
                            entry.state = ProcessState::Running;
                        }
                    }
                }
                ConfirmationResult::Approved => {
                    // Transition back to Running
                    {
                        let table = clank_process::process_table();
                        let mut tg = table.write().await;
                        if let Some(entry) = tg.get_mut(pid) {
                            entry.state = ProcessState::Running;
                        }
                    }
                }
            }
        }
    }
    // --- End authorization gate ---

    // Handle exec semantics after authorization gate
    if cmd_name == "exec" {
        // execute_exec uses the effective command (without sudo prefix)
        return execute_exec(shell, effective_command, params).await;
    }

    // Emit "exec" audit event
    emit_log_event("exec", pid.0, serde_json::json!({ "cmd": run_command }));

    // Execute command -- NO lock held across await
    let result = shell.run_string(run_command, params).await;

    // Map exit code and transition to zombie
    let exit_code = match &result {
        Ok(r) => ExitCode::from(r.exit_code),
        Err(_) => ExitCode::Error,
    };

    {
        let table = clank_process::process_table();
        let mut guard = table.write().await;
        guard.transition_to_zombie(pid, exit_code);
    }

    // Emit "exit" audit event
    emit_log_event(
        "exit",
        pid.0,
        serde_json::json!({ "code": u8::from(exit_code) }),
    );

    // Append to transcript (AFTER all process table operations -- prevents lock ordering deadlock)
    if !is_meta_command(run_command)
        && let Some(tx) = clank_transcript::try_transcript()
    {
        let mut t = tx.write().unwrap_or_else(|p| p.into_inner());
        t.append(clank_transcript::TranscriptEntry::CommandOutput(
            clank_transcript::CommandRecord {
                timestamp: chrono::Utc::now(),
                pid: pid.0,
                cwd: std::env::current_dir()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| "?".to_string()),
                command: command.to_string(),
                stdout: String::new(),
                stderr: String::new(),
                exit_code: u8::from(exit_code),
                duration: cmd_start.elapsed(),
            },
        ));
    }

    result.map_err(Into::into)
}

/// Return the higher (more restrictive) of two authorization policies.
/// SudoOnly > Confirm > Allow.
fn higher_policy(a: AuthorizationPolicy, b: AuthorizationPolicy) -> AuthorizationPolicy {
    fn rank(p: AuthorizationPolicy) -> u8 {
        match p {
            AuthorizationPolicy::Allow => 0,
            AuthorizationPolicy::Confirm => 1,
            AuthorizationPolicy::SudoOnly => 2,
        }
    }
    if rank(b) > rank(a) { b } else { a }
}

/// Execute a pipeline command with parent-child PID modeling.
///
/// Allocates a parent PID with ProcessKind::Pipeline, child PIDs for each segment,
/// executes via brush-core, then transitions all to Zombie.
pub async fn execute_pipeline(
    shell: &mut Shell,
    command: &str,
    params: &brush_core::ExecutionParameters,
) -> Result<brush_core::ExecutionResult, anyhow::Error> {
    let pipeline_start = Instant::now();

    let segments: Vec<&str> = pipeline_segments(command)
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .collect();

    // Degenerate pipeline (e.g., " | " or "echo | ") -- fall back to single command
    if segments.len() < 2 {
        let single = segments.first().map(|s| s.trim()).unwrap_or("");
        if single.is_empty() {
            // All segments empty -- nothing to run
            return Ok(brush_core::ExecutionResult::new(1));
        }
        // Single non-empty segment -- run as plain command
        return Box::pin(execute_command(shell, single, params)).await;
    }

    // Allocate pipeline parent PID
    let pipeline_pid = {
        let table = clank_process::process_table();
        let mut guard = table.write().await;
        let pid = guard.allocate_pid();
        guard.insert(ProcessEntry {
            pid,
            ppid: Pid(1),
            state: ProcessState::Running,
            command: command.to_string(),
            start_time: Instant::now(),
            exit_code: None,
            kind: ProcessKind::Pipeline {
                children: Vec::new(),
            },
        });
        pid
    }; // Lock released

    // Allocate child PIDs for each segment
    let mut child_pids = Vec::new();
    {
        let table = clank_process::process_table();
        let mut guard = table.write().await;
        for segment in &segments {
            let segment = segment.trim();
            let cmd_name = first_token(segment);
            let kind = kind_for_command(cmd_name);
            let child_pid = guard.allocate_pid();
            guard.insert(ProcessEntry {
                pid: child_pid,
                ppid: pipeline_pid,
                state: ProcessState::Running,
                command: segment.to_string(),
                start_time: Instant::now(),
                exit_code: None,
                kind,
            });
            child_pids.push(child_pid);
        }
    } // Lock released

    // --- Pipeline authorization gate ---
    // Resolve policy for each segment, take the highest tier (SudoOnly > Confirm > Allow)
    // Sudo detection: conservative approach -- check first token of full pipeline command
    let (pipeline_sudo, _) = clank_auth::strip_sudo_prefix(command);

    if let Some(auth) = clank_auth::try_auth() {
        let (highest_policy, is_agent) = {
            // Check ManifestRegistry for per-segment policies first
            let manifest_policies: Vec<Option<AuthorizationPolicy>> =
                if let Some(reg) = clank_manifest::try_registry() {
                    let guard = reg.read().unwrap_or_else(|p| p.into_inner());
                    segments
                        .iter()
                        .map(|s| {
                            let seg_name = first_token(s.trim());
                            guard.get(seg_name).map(|m| m.authorization_policy)
                        })
                        .collect()
                } else {
                    segments.iter().map(|_| None).collect()
                }; // ManifestRegistry lock released

            let guard = auth.read().unwrap_or_else(|p| p.into_inner());
            let mut highest = AuthorizationPolicy::Allow;
            for (i, segment) in segments.iter().enumerate() {
                let seg = segment.trim();
                let heuristic = guard.policy_engine.resolve(seg);
                let policy = match &manifest_policies[i] {
                    Some(mp) => higher_policy(*mp, heuristic),
                    None => heuristic,
                };
                highest = higher_policy(highest, policy);
            }
            (highest, guard.is_agent_context)
        };

        let effective_sudo = if is_agent { false } else { pipeline_sudo };

        let auth_result = match highest_policy {
            AuthorizationPolicy::Allow => None,
            AuthorizationPolicy::Confirm if effective_sudo => None,
            AuthorizationPolicy::Confirm if is_agent => {
                Some((highest_policy, ConfirmationResult::Denied))
            }
            AuthorizationPolicy::Confirm => {
                let already_approved = {
                    let guard = auth.read().unwrap_or_else(|p| p.into_inner());
                    guard
                        .session_approvals
                        .contains(&AuthorizationPolicy::Confirm)
                };
                if already_approved {
                    None
                } else {
                    {
                        let table = clank_process::process_table();
                        let mut guard = table.write().await;
                        if let Some(entry) = guard.get_mut(pipeline_pid) {
                            entry.state = ProcessState::Pending;
                        }
                    }
                    let prompt = ConfirmationPrompt {
                        command: command.to_string(),
                        policy: highest_policy,
                        pid: pipeline_pid.0,
                    };
                    Some((highest_policy, prompt.display_and_wait()))
                }
            }
            AuthorizationPolicy::SudoOnly if effective_sudo => None,
            AuthorizationPolicy::SudoOnly if is_agent => {
                Some((highest_policy, ConfirmationResult::Denied))
            }
            AuthorizationPolicy::SudoOnly => Some((highest_policy, ConfirmationResult::Denied)),
        };

        if let Some((policy, result)) = auth_result {
            record_auth_event(policy, &result, command);
            match result {
                ConfirmationResult::Denied => {
                    // Transition all children and parent to Zombie
                    {
                        let table = clank_process::process_table();
                        let mut guard = table.write().await;
                        for &child_pid in &child_pids {
                            guard.transition_to_zombie(child_pid, ExitCode::AuthDenied);
                        }
                        update_pipeline_children(&mut guard, pipeline_pid, &child_pids);
                        guard.transition_to_zombie(pipeline_pid, ExitCode::AuthDenied);
                    }
                    let policy_name = clank_auth::confirmation::format_policy_name(&policy);
                    eprintln!(
                        "clank: authorization denied: `{}` (policy: {})",
                        command, policy_name
                    );
                    emit_log_event(
                        "auth_denied",
                        pipeline_pid.0,
                        serde_json::json!({
                            "cmd": command,
                            "policy": format!("{:?}", policy)
                        }),
                    );
                    return Ok(brush_core::ExecutionResult::new(5));
                }
                ConfirmationResult::ApprovedAll => {
                    {
                        let mut guard = auth.write().unwrap_or_else(|p| p.into_inner());
                        guard.session_approvals.insert(policy);
                    } // auth guard dropped before await
                    {
                        let table = clank_process::process_table();
                        let mut tg = table.write().await;
                        if let Some(entry) = tg.get_mut(pipeline_pid) {
                            entry.state = ProcessState::Running;
                        }
                    }
                }
                ConfirmationResult::Approved => {
                    let table = clank_process::process_table();
                    let mut tg = table.write().await;
                    if let Some(entry) = tg.get_mut(pipeline_pid) {
                        entry.state = ProcessState::Running;
                    }
                }
            }
        }
    }
    // --- End pipeline authorization gate ---

    // Emit "exec" audit event for pipeline
    emit_log_event(
        "exec",
        pipeline_pid.0,
        serde_json::json!({ "cmd": command }),
    );

    // Strip sudo prefix before execution (sudo is a clank authorization concept, not a real command)
    let (_, effective_pipeline) = clank_auth::strip_sudo_prefix(command);
    let result = shell.run_string(effective_pipeline, params).await;

    // Map exit code (pipeline exit = last segment's exit code per bash behavior)
    let exit_code = match &result {
        Ok(r) => ExitCode::from(r.exit_code),
        Err(_) => ExitCode::Error,
    };

    // Transition all children and parent to Zombie, populate children vec
    {
        let table = clank_process::process_table();
        let mut guard = table.write().await;

        // Transition each child to Zombie
        for &child_pid in &child_pids {
            guard.transition_to_zombie(child_pid, exit_code);
        }

        // Update children vec then transition parent to Zombie
        update_pipeline_children(&mut guard, pipeline_pid, &child_pids);
        guard.transition_to_zombie(pipeline_pid, exit_code);
    }

    // Emit "exit" audit event for pipeline
    emit_log_event(
        "exit",
        pipeline_pid.0,
        serde_json::json!({ "code": u8::from(exit_code) }),
    );

    // Append to transcript (AFTER all process table operations)
    if !is_meta_command(command)
        && let Some(tx) = clank_transcript::try_transcript()
    {
        let mut t = tx.write().unwrap_or_else(|p| p.into_inner());
        t.append(clank_transcript::TranscriptEntry::CommandOutput(
            clank_transcript::CommandRecord {
                timestamp: chrono::Utc::now(),
                pid: pipeline_pid.0,
                cwd: std::env::current_dir()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| "?".to_string()),
                command: command.to_string(),
                stdout: String::new(),
                stderr: String::new(),
                exit_code: u8::from(exit_code),
                duration: pipeline_start.elapsed(),
            },
        ));
    }

    result.map_err(Into::into)
}

/// Update the children vec on a Pipeline entry.
fn update_pipeline_children(
    table: &mut clank_process::ProcessTable,
    pipeline_pid: Pid,
    child_pids: &[Pid],
) {
    if let Some(entry) = table.get_mut(pipeline_pid)
        && let ProcessKind::Pipeline { ref mut children } = entry.kind
    {
        *children = child_pids.to_vec();
    }
}

/// Execute an exec command: run the target, update PID 1, set exec flag.
async fn execute_exec(
    shell: &mut Shell,
    command: &str,
    params: &brush_core::ExecutionParameters,
) -> Result<brush_core::ExecutionResult, anyhow::Error> {
    // Strip "exec " prefix to get target command
    let target = command.strip_prefix("exec ").unwrap_or("").trim();

    // Bare "exec" with no target is a no-op (matches bash behavior)
    if target.is_empty() {
        return Ok(brush_core::ExecutionResult::success());
    }

    // Update PID 1's command and kind to the exec'd command
    {
        let table = clank_process::process_table();
        let mut guard = table.write().await;
        if let Some(entry) = guard.get_mut(Pid(1)) {
            entry.command = target.to_string();
            entry.kind = kind_for_command(first_token(target));
        }
    }

    // Execute the target command
    let result = shell.run_string(target, params).await;

    // Set exec flag so the main loop exits
    request_exec();

    result.map_err(Into::into)
}
