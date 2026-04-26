use anyhow::Result;

fn main() -> Result<()> {
    let rt = clank_core::platform::build_tokio_runtime()?;
    rt.block_on(run())
}

async fn run() -> Result<()> {
    // Initialize the global process table before any command execution.
    clank_process::init_process_table();

    // Initialize the global transcript with configurable token budget.
    let token_budget = std::env::var("CLANK_TOKEN_BUDGET")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100_000);
    clank_transcript::init_transcript(clank_transcript::TranscriptConfig { token_budget });

    let args: Vec<String> = std::env::args().collect();

    // Check for -c <command> flag
    if let Some(cmd_str) = parse_command_flag(&args) {
        return run_command(cmd_str).await;
    }

    // Interactive mode
    #[cfg(feature = "interactive")]
    {
        #[allow(clippy::needless_return)]
        return run_interactive().await;
    }

    #[cfg(not(feature = "interactive"))]
    {
        // Non-interactive, no -c flag: read from stdin
        run_stdin().await
    }
}

/// Parse -c <command> from CLI arguments.
fn parse_command_flag(args: &[String]) -> Option<String> {
    let mut iter = args.iter().skip(1); // skip binary name
    while let Some(arg) = iter.next() {
        if arg == "-c" {
            return iter.next().cloned();
        }
    }
    None
}

/// Run a single command string and exit.
async fn run_command(command: String) -> Result<()> {
    let mut shell = clank_core::create_shell().await?;
    let params = shell.default_exec_params();
    let result = clank_core::execution::execute_command(&mut shell, &command, &params).await?;

    // Check exec semantics
    if clank_core::execution::is_exec_requested() {
        let code = u8::from(result.exit_code);
        std::process::exit(i32::from(code));
    }

    let code = u8::from(result.exit_code);
    if code != 0 {
        std::process::exit(i32::from(code));
    }
    Ok(())
}

/// Run the interactive shell loop using brush-interactive.
///
/// We implement our own loop (instead of `run_interactively()`) so that every
/// command passes through `execute_command()`, which handles:
///   - Process table PID allocation / zombie transition
///   - Audit event emission to /var/log/shell.log
///   - /proc/self PID tracking
#[cfg(feature = "interactive")]
#[allow(clippy::result_large_err)]
async fn run_interactive() -> Result<()> {
    use brush_interactive::{InteractivePrompt, InteractiveShell, ReadResult};
    use std::collections::HashSet;
    use std::io::{IsTerminal, Write as _};

    let options = brush_interactive::Options {
        shell: clank_core::shell::create_options(true),
        disable_bracketed_paste: false,
        disable_color: false,
        disable_highlighting: false,
    };
    let mut interactive = brush_interactive::ReedlineShell::new(options).await?;
    let completion_engine = clank_core::completion::CompletionEngine::new();
    let mut recall_history: Vec<String> = Vec::new();
    let mut aliases_written = HashSet::new();

    // Set $PATH to the VFS value (create_options can't do this itself)
    {
        let mut shell = interactive.shell_mut();
        let s = shell.as_mut();
        s.env
            .update_or_add(
                "PATH",
                brush_core::variables::ShellValueLiteral::Scalar(
                    clank_core::shell::VFS_PATH.to_string(),
                ),
                |_| Ok(()),
                brush_core::env::EnvironmentLookup::Anywhere,
                brush_core::env::EnvironmentScope::Global,
            )
            .map_err(|e| anyhow::anyhow!("failed to set PATH: {e}"))?;
    }

    // Initialize auth state and register redaction filter on transcript.
    clank_core::shell::init_auth_for_shell();

    // Acquire terminal control if stdin is a terminal.
    if std::io::stdin().is_terminal() {
        brush_core::terminal::TerminalControl::acquire()?;
    }

    loop {
        // Check for completed jobs and compose the prompt (via shell_mut borrow).
        let prompt = {
            let mut shell = interactive.shell_mut();
            let s = shell.as_mut();
            s.check_for_completed_jobs()?;

            // Run PROMPT_COMMAND if set
            if let Some(prompt_cmd_var) = s.env_var("PROMPT_COMMAND")
                && let brush_core::ShellValue::String(cmd_str) = prompt_cmd_var.value()
            {
                let cmd_owned = cmd_str.to_owned();
                let prev_last_result = s.last_result();
                let prev_statuses = s.last_pipeline_statuses.clone();
                let params = s.default_exec_params();
                let _ = s.run_string(cmd_owned, &params).await;
                s.last_pipeline_statuses = prev_statuses;
                *s.last_exit_status_mut() = prev_last_result;
            }

            InteractivePrompt {
                prompt: s.compose_prompt().await?,
                alt_side_prompt: s.compose_alt_side_prompt().await?,
                continuation_prompt: s.compose_continuation_prompt().await?,
            }
        };

        match interactive.read_line(prompt)? {
            ReadResult::Input(line) => {
                let expanded_line =
                    match clank_core::shell::expand_history_recall(&recall_history, &line) {
                        Ok(Some(expanded)) => expanded,
                        Ok(None) => line,
                        Err(e) => {
                            let shell = interactive.shell();
                            let mut stderr = shell.as_ref().stderr();
                            writeln!(stderr, "{e}")?;
                            continue;
                        }
                    };

                // Completion engine integration point for interactive input flow.
                // Reedline manages key events; this hook keeps clank completion semantics
                // in the read/execute cycle and preserves execute_command routing.
                let _ = completion_engine.complete(&clank_core::completion::CompletionRequest {
                    cursor: expanded_line.len(),
                    line: expanded_line.clone(),
                    tab_count: 1,
                });

                // Add to history
                {
                    let mut shell = interactive.shell_mut();
                    shell
                        .as_mut()
                        .add_to_history(expanded_line.trim_end_matches('\n'))?;
                }
                recall_history.push(expanded_line.trim_end_matches('\n').to_string());

                // Persist interactive alias declarations for restart availability.
                let _ = clank_core::shell::persist_alias_to_profile(
                    expanded_line.trim_end_matches('\n'),
                    &mut aliases_written,
                );

                // Execute through our wrapper (PID + audit logging)
                let result = {
                    let mut shell = interactive.shell_mut();
                    let s = shell.as_mut();
                    let params = s.default_exec_params();
                    clank_core::execution::execute_command(s, &expanded_line, &params).await
                };

                match result {
                    Ok(ref r)
                        if matches!(
                            r.next_control_flow,
                            brush_core::results::ExecutionControlFlow::ExitShell
                        ) =>
                    {
                        break;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        let shell = interactive.shell();
                        let mut stderr = shell.as_ref().stderr();
                        writeln!(stderr, "clank: error: {e}")?;
                    }
                }

                // Check exec flag
                if clank_core::execution::is_exec_requested() {
                    break;
                }

                if interactive.shell().as_ref().options.exit_after_one_command {
                    break;
                }
            }
            ReadResult::BoundCommand(cmd) => {
                // Bound commands (key bindings) run directly via shell
                let mut shell = interactive.shell_mut();
                let s = shell.as_mut();
                let params = s.default_exec_params();
                match s.run_string(cmd, &params).await {
                    Ok(_) => {}
                    Err(e) => {
                        let mut stderr = s.stderr();
                        let _ = s.display_error(&mut stderr, &e).await;
                    }
                }
            }
            ReadResult::Eof => break,
            ReadResult::Interrupted => {
                let mut shell = interactive.shell_mut();
                let result: brush_core::ExecutionResult =
                    brush_core::ExecutionExitCode::Interrupted.into();
                *shell.as_mut().last_exit_status_mut() = result.exit_code.into();
            }
        }
    }

    writeln!(interactive.shell().as_ref().stderr(), "exit")?;

    if let Err(e) = interactive.shell_mut().as_mut().save_history() {
        eprintln!("clank: couldn't save history: {e}");
    }
    interactive.shell_mut().as_mut().on_exit().await?;

    Ok(())
}

/// Read commands from stdin (non-interactive fallback).
#[cfg(not(feature = "interactive"))]
async fn run_stdin() -> Result<()> {
    use std::io::Read;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    if !input.is_empty() {
        run_command(input).await?;
    }
    Ok(())
}
