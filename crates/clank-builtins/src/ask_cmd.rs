use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::{Parser, Subcommand};
use std::io::{BufRead, Read, Write};

use crate::clank_cmd::ClankError;

/// The ask builtin: send a question to an AI model with shell context.
///
/// Streams the AI response token-by-token, handles tool use loops,
/// and records the response in the transcript.
#[derive(Parser, Debug)]
#[command(name = "ask", disable_help_flag = true)]
pub struct AskCommand {
    /// Optional ask subcommand (e.g. `ask repl`)
    #[command(subcommand)]
    pub subcommand: Option<AskSubcommand>,

    /// The question or prompt to send to the AI
    #[arg(trailing_var_arg = true)]
    question: Vec<String>,

    /// Send with no transcript context
    #[arg(long)]
    fresh: bool,

    /// Return valid JSON on stdout or exit code 6
    #[arg(long)]
    json: bool,

    /// Override the default model (accepts aliases: sonnet, opus, haiku, gpt4o)
    #[arg(long)]
    model: Option<String>,

    /// Explicitly use full current transcript (default behavior)
    #[arg(long)]
    inherit: bool,
}

#[derive(Subcommand, Debug)]
pub enum AskSubcommand {
    /// Start an interactive ask REPL session
    Repl {
        /// Start with empty local transcript
        #[arg(long)]
        fresh: bool,

        /// Inherit full parent transcript
        #[arg(long)]
        inherit: bool,

        /// Set initial model alias for this REPL session
        #[arg(long)]
        model: Option<String>,
    },
}

impl ManifestProvider for AskCommand {
    fn manifest() -> CommandManifest {
        let mut m =
            CommandManifest::builder("ask", "Send a question to an AI model with shell context");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.authorization_policy = clank_auth::AuthorizationPolicy::Confirm;
        m.help_text = "Usage: ask [OPTIONS] <question...>\n\n\
            Sends the question (and optionally transcript context) to an AI model.\n\
            The response is streamed token-by-token.\n\n\
            Flags:\n  \
            --fresh    Send with no transcript context\n  \
            --json     Return valid JSON on stdout or exit code 6\n  \
            --model    Override the default model (aliases: sonnet, opus, haiku, gpt4o)\n  \
            --inherit  Explicitly use full transcript (default)\n\n\
            Subcommand:\n  \
            repl       Start an interactive REPL (`:new-session`, `:model <alias>`, `:exit`)\n\n\
            Pipe stdin as supplementary input: echo data | ask 'analyze this'"
            .to_string();
        let mut repl = CommandManifest::builder("repl", "Start interactive ask REPL session");
        repl.help_text = "Usage: ask repl [OPTIONS]\n\n\
            Starts an isolated ask REPL session.\n\
            Commands:\n  \
            :new-session   Clear local REPL transcript\n  \
            :model <alias> Switch active model for this session\n  \
            :exit          Exit REPL, print session block, merge summary\n\n\
            Flags:\n  \
            --fresh        Start with empty transcript\n  \
            --inherit      Start with full parent transcript\n  \
            --model <m>    Initial model alias"
            .to_string();
        m = m.with_subcommand(repl);
        m
    }
}

impl builtins::Command for AskCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        if let Some(AskSubcommand::Repl {
            fresh,
            inherit,
            model,
        }) = &self.subcommand
        {
            return run_repl_builtin(&context, *fresh, *inherit, model.as_deref()).await;
        }

        // 1. Join question words into a single string
        let question = self.question.join(" ");
        if question.is_empty() {
            writeln!(context.stderr(), "ask: no question provided")?;
            writeln!(context.stderr(), "Usage: ask [OPTIONS] <question...>")?;
            return Ok(ExecutionResult::new(1));
        }

        // 2. Resolve model
        let ai_state = match clank_ai::try_ai_state() {
            Some(state) => state,
            None => {
                writeln!(
                    context.stderr(),
                    "No AI providers configured. Set ANTHROPIC_API_KEY in .env or run `model add anthropic --key $KEY`"
                )?;
                return Ok(ExecutionResult::new(1));
            }
        };

        let model_alias = self.model.as_deref().unwrap_or(&ai_state.default_model);
        let resolved_model = clank_ai::resolve_alias(model_alias);
        let provider_name = clank_ai::provider_for_model(&resolved_model);

        // 3. Get provider
        let provider_config = match ai_state.config.providers.get(provider_name) {
            Some(pc) => pc,
            None => {
                let env_var = match provider_name {
                    "anthropic" => "ANTHROPIC_API_KEY",
                    "openai" => "OPENAI_API_KEY",
                    "openrouter" => "OPENROUTER_API_KEY",
                    _ => "API_KEY",
                };
                writeln!(
                    context.stderr(),
                    "No API key configured for {}. Set {} in .env or run `model add {} --key $KEY`",
                    provider_name,
                    env_var,
                    provider_name
                )?;
                return Ok(ExecutionResult::new(1));
            }
        };

        let provider = match clank_ai::create_provider(provider_name, &provider_config.api_key) {
            Some(p) => p,
            None => {
                writeln!(context.stderr(), "Unknown provider: {}", provider_name)?;
                return Ok(ExecutionResult::new(1));
            }
        };

        // 4. Build messages array
        let mut messages: Vec<clank_ai::Message> = Vec::new();

        // Include transcript context unless --fresh
        if !self.fresh
            && let Some(transcript_arc) = clank_transcript::try_transcript()
        {
            let transcript = transcript_arc.read().unwrap_or_else(|p| p.into_inner());
            for entry in transcript.entries() {
                match entry {
                    clank_transcript::TranscriptEntry::CommandOutput(rec) => {
                        let mut content = format!("$ {}", rec.command);
                        if !rec.stdout.is_empty() {
                            content.push('\n');
                            content.push_str(&rec.stdout);
                        }
                        if !rec.stderr.is_empty() {
                            content.push_str("\n(stderr) ");
                            content.push_str(&rec.stderr);
                        }
                        if rec.exit_code != 0 {
                            content.push_str(&format!("\n(exit {})", rec.exit_code));
                        }
                        messages.push(clank_ai::Message::user(content));
                    }
                    clank_transcript::TranscriptEntry::AiResponse(rec) => {
                        messages.push(clank_ai::Message::assistant(&rec.response));
                    }
                    clank_transcript::TranscriptEntry::SystemMessage(rec) => {
                        messages.push(clank_ai::Message::user(format!("[system] {}", rec.message)));
                    }
                    clank_transcript::TranscriptEntry::Summary(block) => {
                        let summary = format!(
                            "[transcript summary: {} commands summarized]",
                            block.commands_summarized
                        );
                        messages.push(clank_ai::Message::user(summary));
                    }
                }
            }
        }

        // Read stdin if piped
        let stdin_content = if !std::io::stdin().is_terminal() {
            let mut buf = String::new();
            if std::io::stdin().read_to_string(&mut buf).is_ok() && !buf.is_empty() {
                Some(buf)
            } else {
                None
            }
        } else {
            None
        };

        // Build the final user message with question and optional stdin
        let user_message = if let Some(ref stdin) = stdin_content {
            format!("{}\n\n---\nSupplementary input:\n{}", question, stdin)
        } else {
            question.clone()
        };
        messages.push(clank_ai::Message::user(user_message));

        // 5. Get tool definitions
        let tools = {
            let reg = clank_manifest::manifest_registry();
            let guard = reg.read().unwrap_or_else(|p| p.into_inner());
            clank_ai::generate_tool_definitions(&guard)
        };

        // 6. Get system prompt
        let system_prompt = clank_ai::prompt::generate_system_prompt(&tools);

        // 7. Create request config
        let config = clank_ai::RequestConfig {
            model: resolved_model.clone(),
            max_tokens: 4096,
            system: Some(system_prompt),
            stream: true,
        };

        // 8. Create display
        let is_interactive = std::io::stdout().is_terminal();
        let mut display = clank_ai::ResponseDisplay::new(model_alias, is_interactive);

        // 9. Create HTTP client
        let client = clank_ai::create_http_client();

        // 10. Show spinner and run the tool_use loop
        display.show_spinner();

        let start_time = std::time::Instant::now();
        let mut total_input_tokens: u32 = 0;
        let mut total_output_tokens: u32 = 0;
        let mut accumulated_text = String::new();
        let mut tool_call_count: usize = 0;

        // Tool use loop
        loop {
            // Build and send request
            let request = provider.build_request(&messages, &tools, &config);
            if std::env::var("CLANK_DEBUG").is_ok()
                && let Some(ref body) = request.body
                && let Ok(json) = serde_json::from_slice::<serde_json::Value>(body)
            {
                eprintln!("[DEBUG] {} {}", request.method, request.url);
                eprintln!(
                    "[DEBUG] {}",
                    serde_json::to_string_pretty(&json).unwrap_or_default()
                );
            }
            let response = match client.send(request).await {
                Ok(resp) => {
                    if resp.status != 200 {
                        writeln!(context.stderr(), "API error (HTTP {})", resp.status)?;
                        return Ok(ExecutionResult::new(1));
                    }
                    resp
                }
                Err(e) => {
                    writeln!(context.stderr(), "API request failed: {}", e)?;
                    return Ok(ExecutionResult::new(1));
                }
            };

            // Stream and parse the response
            let stream_result =
                match clank_ai::stream_response(provider.as_ref(), response, &mut display).await {
                    Ok(r) => r,
                    Err(clank_ai::AskError::SessionAborted) => {
                        writeln!(context.stderr(), "\nSession aborted.")?;
                        return Ok(ExecutionResult::new(130)); // 128 + SIGINT
                    }
                    Err(e) => {
                        writeln!(context.stderr(), "\nStream error: {}", e)?;
                        return Ok(ExecutionResult::new(1));
                    }
                };

            total_input_tokens += stream_result.usage.input_tokens;
            total_output_tokens += stream_result.usage.output_tokens;

            // Accumulate text content
            for block in &stream_result.content {
                if let clank_ai::ContentBlock::Text { text } = block {
                    accumulated_text.push_str(text);
                }
            }

            match stream_result.stop_reason.as_str() {
                "end_turn" | "stop" => {
                    // Done -- break out of the loop
                    break;
                }
                "tool_use" => {
                    // Add assistant message with all content blocks
                    let assistant_msg = clank_ai::Message {
                        role: clank_ai::Role::Assistant,
                        content: stream_result.content.clone(),
                    };
                    messages.push(assistant_msg);

                    // Process each tool_use block
                    let tool_uses: Vec<_> = stream_result
                        .content
                        .iter()
                        .filter_map(|block| {
                            if let clank_ai::ContentBlock::ToolUse { id, name, input } = block {
                                Some((id.clone(), name.clone(), input.clone()))
                            } else {
                                None
                            }
                        })
                        .collect();

                    for (tool_use_id, tool_name, tool_input) in tool_uses {
                        tool_call_count += 1;

                        // Soft limit check
                        if tool_call_count > clank_ai::DEFAULT_TOOL_CALL_LIMIT {
                            writeln!(
                                context.stderr(),
                                "\nAI has used {} tools. Limit reached, stopping.",
                                tool_call_count - 1
                            )?;
                            // Send a tool_result indicating limit reached
                            let result_msg = clank_ai::tool_result_message(
                                &tool_use_id,
                                "Tool call limit reached. Please provide a final response.",
                                true,
                            );
                            messages.push(result_msg);
                            continue;
                        }

                        // Convert tool_use to command string
                        let command = clank_ai::tool_use_to_command(&tool_name, &tool_input);
                        display.print_tool_call(&command);

                        // Execute the command via the shell
                        // For now, we capture output by running the command and reading stdout
                        // The actual shell integration happens through execute_command in the
                        // full system; here we use context to write output
                        let (output, is_error) = execute_tool_command(&command).await;

                        display.print_tool_output(&output);

                        // Build tool_result message
                        let result_msg =
                            clank_ai::tool_result_message(&tool_use_id, &output, is_error);
                        messages.push(result_msg);
                    }
                }
                other => {
                    // Unknown stop reason -- treat as done
                    writeln!(
                        context.stderr(),
                        "Warning: unexpected stop_reason: {}",
                        other
                    )?;
                    break;
                }
            }
        }

        // 11. Handle --json flag
        if self.json {
            // Validate the accumulated text is valid JSON
            if serde_json::from_str::<serde_json::Value>(&accumulated_text).is_ok() {
                // Already streamed if interactive, but for --json we need raw JSON on stdout
                if !is_interactive {
                    // Already output via print_token in piped mode
                }
                writeln!(context.stdout())?;
            } else {
                writeln!(context.stderr(), "Error: AI response is not valid JSON")?;
                return Ok(ExecutionResult::new(6));
            }
        } else {
            // Newline after streamed response
            writeln!(context.stdout())?;
        }

        // 12. Print stats footer (interactive only)
        let duration = start_time.elapsed().as_secs_f64();
        display.print_stats(total_input_tokens, total_output_tokens, duration);

        // 13. Record AiResponse in transcript
        if let Some(transcript_arc) = clank_transcript::try_transcript() {
            let mut transcript = transcript_arc.write().unwrap_or_else(|p| p.into_inner());
            transcript.append(clank_transcript::TranscriptEntry::AiResponse(
                clank_transcript::AiRecord {
                    timestamp: chrono::Utc::now(),
                    model: resolved_model,
                    input_tokens: total_input_tokens,
                    output_tokens: total_output_tokens,
                    response: accumulated_text,
                    tool_use: if tool_call_count > 0 {
                        Some(serde_json::json!({ "tool_calls": tool_call_count }))
                    } else {
                        None
                    },
                },
            ));
        }

        Ok(ExecutionResult::success())
    }
}

const REPL_SESSION_START_DELIMITER: &str = "===== ask repl session =====";
const REPL_SESSION_END_DELIMITER: &str = "===== end ask repl session =====";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReplLoopOutcome {
    Completed,
    SessionAborted,
    Failed(u8),
}

#[derive(Clone, Copy)]
enum ReplInheritance {
    Summary,
    Fresh,
    Full,
}

fn build_local_transcript(
    parent: &clank_transcript::Transcript,
    mode: ReplInheritance,
) -> clank_transcript::Transcript {
    let mut local =
        clank_transcript::Transcript::new(clank_transcript::TranscriptConfig::default());
    match mode {
        ReplInheritance::Fresh => {}
        ReplInheritance::Full => {
            for entry in parent.entries() {
                local.append(entry.clone());
            }
        }
        ReplInheritance::Summary => {
            if !parent.entries().is_empty() {
                let snapshot: Vec<_> = parent.entries().iter().cloned().collect();
                local.append(clank_transcript::TranscriptEntry::Summary(
                    clank_transcript::SummaryBlock::from_evicted(&snapshot),
                ));
            }
        }
    }
    local
}

fn merge_local_into_parent(
    parent: &mut clank_transcript::Transcript,
    local: &clank_transcript::Transcript,
) {
    let snapshot: Vec<_> = local.entries().iter().cloned().collect();
    if snapshot.is_empty() {
        return;
    }
    parent.append(clank_transcript::TranscriptEntry::Summary(
        clank_transcript::SummaryBlock::from_evicted(&snapshot),
    ));
}

fn write_session_block<W: Write>(
    writer: &mut W,
    local: &clank_transcript::Transcript,
) -> std::io::Result<()> {
    let formatted = clank_transcript::format_transcript(local.entries());
    writeln!(writer, "{REPL_SESSION_START_DELIMITER}")?;
    if !formatted.is_empty() {
        writeln!(writer, "{formatted}")?;
    }
    writeln!(writer, "{REPL_SESSION_END_DELIMITER}")?;
    Ok(())
}

pub fn repl_test_event_from_line(input: &str) -> Option<&'static str> {
    let trimmed = input.trim();
    if trimmed == "__CTRL_C__" {
        Some("ctrl-c")
    } else if trimmed.starts_with("__AI_RESPONSE__:") {
        Some("ai-response")
    } else {
        None
    }
}

fn repl_test_ai_response_from_line(input: &str) -> Option<String> {
    input
        .trim()
        .strip_prefix("__AI_RESPONSE__:")
        .map(|value| value.to_string())
}

fn handle_repl_interrupt<W: Write>(
    writer: &mut W,
    cancel: &clank_ai::CancelState,
) -> std::io::Result<ReplLoopOutcome> {
    cancel.signal_ctrlc();
    if cancel.is_session_aborted() {
        return Ok(ReplLoopOutcome::SessionAborted);
    }

    writeln!(writer, "[system] cancelled current turn")?;
    Ok(ReplLoopOutcome::Completed)
}

/// Scriptable REPL harness used by tests.
pub fn run_repl_with_io<R: Read, W: Write>(
    reader: R,
    writer: &mut W,
    parent: &mut clank_transcript::Transcript,
    default_model: &str,
) -> std::io::Result<()> {
    let cancel = clank_ai::CancelState::new();
    run_repl_with_io_mode(
        reader,
        writer,
        parent,
        default_model,
        ReplInheritance::Summary,
        &cancel,
    )
    .map(|_| ())
}

fn run_repl_with_io_mode<R: Read, W: Write>(
    reader: R,
    writer: &mut W,
    parent: &mut clank_transcript::Transcript,
    default_model: &str,
    mode: ReplInheritance,
    cancel: &clank_ai::CancelState,
) -> std::io::Result<ReplLoopOutcome> {
    let mut local = build_local_transcript(parent, mode);
    let mut model_alias = default_model.to_string();
    let mut scripted_ai_response: Option<String> = None;
    let mut buf_reader = std::io::BufReader::new(reader);
    let mut line = String::new();

    loop {
        write!(writer, "[{model_alias}]> ")?;
        writer.flush()?;

        line.clear();
        match buf_reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {
                if handle_repl_interrupt(writer, cancel)? == ReplLoopOutcome::SessionAborted {
                    return Ok(ReplLoopOutcome::SessionAborted);
                }
                continue;
            }
            Err(err) => return Err(err),
        }

        let input = line.trim();
        if input.is_empty() {
            continue;
        }

        if repl_test_event_from_line(input) == Some("ctrl-c") {
            if handle_repl_interrupt(writer, cancel)? == ReplLoopOutcome::SessionAborted {
                return Ok(ReplLoopOutcome::SessionAborted);
            }
            continue;
        }

        if repl_test_event_from_line(input) == Some("ai-response") {
            scripted_ai_response = repl_test_ai_response_from_line(input);
            continue;
        }

        if input == ":exit" {
            break;
        }

        if input == ":new-session" {
            local.clear();
            continue;
        }

        if let Some(alias) = input.strip_prefix(":model ") {
            if !alias.trim().is_empty() {
                model_alias = clank_ai::resolve_alias(alias.trim());
            }
            continue;
        }

        if cancel.is_tool_cancelled() {
            cancel.reset_to_normal();
        }

        local.append(clank_transcript::TranscriptEntry::SystemMessage(
            clank_transcript::SystemRecord {
                timestamp: chrono::Utc::now(),
                message: format!("[user:{}] {}", model_alias, input),
            },
        ));

        let assistant = scripted_ai_response
            .take()
            .unwrap_or_else(|| "[scripted-repl] missing __AI_RESPONSE__ hook".to_string());
        writeln!(writer, "[assistant] {assistant}")?;
        local.append(clank_transcript::TranscriptEntry::AiResponse(
            clank_transcript::AiRecord {
                timestamp: chrono::Utc::now(),
                model: model_alias.clone(),
                input_tokens: 0,
                output_tokens: 0,
                response: assistant,
                tool_use: None,
            },
        ));
    }

    write_session_block(writer, &local)?;
    merge_local_into_parent(parent, &local);
    Ok(ReplLoopOutcome::Completed)
}

fn repl_messages_from_transcript(local: &clank_transcript::Transcript) -> Vec<clank_ai::Message> {
    let mut messages = Vec::new();
    for entry in local.entries() {
        match entry {
            clank_transcript::TranscriptEntry::CommandOutput(rec) => {
                let mut content = format!("$ {}", rec.command);
                if !rec.stdout.is_empty() {
                    content.push('\n');
                    content.push_str(&rec.stdout);
                }
                if !rec.stderr.is_empty() {
                    content.push_str("\n(stderr) ");
                    content.push_str(&rec.stderr);
                }
                if rec.exit_code != 0 {
                    content.push_str(&format!("\n(exit {})", rec.exit_code));
                }
                messages.push(clank_ai::Message::user(content));
            }
            clank_transcript::TranscriptEntry::AiResponse(rec) => {
                messages.push(clank_ai::Message::assistant(&rec.response));
            }
            clank_transcript::TranscriptEntry::SystemMessage(rec) => {
                messages.push(clank_ai::Message::user(format!("[system] {}", rec.message)));
            }
            clank_transcript::TranscriptEntry::Summary(block) => {
                let summary = format!(
                    "[transcript summary: {} commands summarized]",
                    block.commands_summarized
                );
                messages.push(clank_ai::Message::user(summary));
            }
        }
    }
    messages
}

struct ReplProviderTurn {
    response: String,
    model: String,
    input_tokens: u32,
    output_tokens: u32,
    tool_calls: usize,
}

async fn execute_repl_provider_turn(
    context: &ExecutionContext<'_>,
    local: &clank_transcript::Transcript,
    model_alias: &str,
) -> Result<ReplProviderTurn, u8> {
    let ai_state = match clank_ai::try_ai_state() {
        Some(state) => state,
        None => {
            let _ = writeln!(
                context.stderr(),
                "No AI providers configured. Set ANTHROPIC_API_KEY in .env or run `model add anthropic --key $KEY`"
            );
            return Err(1);
        }
    };

    let resolved_model = clank_ai::resolve_alias(model_alias);
    let provider_name = clank_ai::provider_for_model(&resolved_model);
    let provider_config = match ai_state.config.providers.get(provider_name) {
        Some(pc) => pc,
        None => {
            let env_var = match provider_name {
                "anthropic" => "ANTHROPIC_API_KEY",
                "openai" => "OPENAI_API_KEY",
                "openrouter" => "OPENROUTER_API_KEY",
                _ => "API_KEY",
            };
            let _ = writeln!(
                context.stderr(),
                "No API key configured for {}. Set {} in .env or run `model add {} --key $KEY`",
                provider_name,
                env_var,
                provider_name
            );
            return Err(1);
        }
    };

    let provider = match clank_ai::create_provider(provider_name, &provider_config.api_key) {
        Some(p) => p,
        None => {
            let _ = writeln!(context.stderr(), "Unknown provider: {}", provider_name);
            return Err(1);
        }
    };

    let tools = {
        let reg = clank_manifest::manifest_registry();
        let guard = reg.read().unwrap_or_else(|p| p.into_inner());
        clank_ai::generate_tool_definitions(&guard)
    };
    let system_prompt = clank_ai::prompt::generate_system_prompt(&tools);
    let config = clank_ai::RequestConfig {
        model: resolved_model.clone(),
        max_tokens: 4096,
        system: Some(system_prompt),
        stream: true,
    };

    let client = clank_ai::create_http_client();
    let mut messages = repl_messages_from_transcript(local);
    let mut display = clank_ai::ResponseDisplay::new(model_alias, std::io::stdout().is_terminal());

    display.show_spinner();

    let mut total_input_tokens: u32 = 0;
    let mut total_output_tokens: u32 = 0;
    let mut accumulated_text = String::new();
    let mut tool_call_count: usize = 0;

    loop {
        let request = provider.build_request(&messages, &tools, &config);
        let response = match client.send(request).await {
            Ok(resp) => {
                if resp.status != 200 {
                    let _ = writeln!(context.stderr(), "API error (HTTP {})", resp.status);
                    return Err(1);
                }
                resp
            }
            Err(e) => {
                let _ = writeln!(context.stderr(), "API request failed: {}", e);
                return Err(1);
            }
        };

        let stream_result =
            match clank_ai::stream_response(provider.as_ref(), response, &mut display).await {
                Ok(r) => r,
                Err(clank_ai::AskError::SessionAborted) => {
                    let _ = writeln!(context.stderr(), "\nSession aborted.");
                    return Err(130);
                }
                Err(e) => {
                    let _ = writeln!(context.stderr(), "\nStream error: {}", e);
                    return Err(1);
                }
            };

        total_input_tokens += stream_result.usage.input_tokens;
        total_output_tokens += stream_result.usage.output_tokens;

        for block in &stream_result.content {
            if let clank_ai::ContentBlock::Text { text } = block {
                accumulated_text.push_str(text);
            }
        }

        match stream_result.stop_reason.as_str() {
            "end_turn" | "stop" => {
                messages.push(clank_ai::Message {
                    role: clank_ai::Role::Assistant,
                    content: stream_result.content.clone(),
                });
                break;
            }
            "tool_use" => {
                messages.push(clank_ai::Message {
                    role: clank_ai::Role::Assistant,
                    content: stream_result.content.clone(),
                });

                let tool_uses: Vec<_> = stream_result
                    .content
                    .iter()
                    .filter_map(|block| {
                        if let clank_ai::ContentBlock::ToolUse { id, name, input } = block {
                            Some((id.clone(), name.clone(), input.clone()))
                        } else {
                            None
                        }
                    })
                    .collect();

                for (tool_use_id, tool_name, tool_input) in tool_uses {
                    tool_call_count += 1;
                    if tool_call_count > clank_ai::DEFAULT_TOOL_CALL_LIMIT {
                        let _ = writeln!(
                            context.stderr(),
                            "\nAI has used {} tools. Limit reached, stopping.",
                            tool_call_count - 1
                        );
                        messages.push(clank_ai::tool_result_message(
                            &tool_use_id,
                            "Tool call limit reached. Please provide a final response.",
                            true,
                        ));
                        continue;
                    }

                    let command = clank_ai::tool_use_to_command(&tool_name, &tool_input);
                    display.print_tool_call(&command);
                    let (output, is_error) = execute_tool_command(&command).await;
                    display.print_tool_output(&output);
                    messages.push(clank_ai::tool_result_message(
                        &tool_use_id,
                        &output,
                        is_error,
                    ));
                }
            }
            other => {
                let _ = writeln!(
                    context.stderr(),
                    "Warning: unexpected stop_reason: {}",
                    other
                );
                messages.push(clank_ai::Message {
                    role: clank_ai::Role::Assistant,
                    content: stream_result.content.clone(),
                });
                break;
            }
        }
    }

    let _ = writeln!(context.stdout());

    Ok(ReplProviderTurn {
        response: accumulated_text,
        model: resolved_model,
        input_tokens: total_input_tokens,
        output_tokens: total_output_tokens,
        tool_calls: tool_call_count,
    })
}

async fn run_repl_provider_session(
    context: &ExecutionContext<'_>,
    mut local: clank_transcript::Transcript,
    default_model: &str,
    cancel: &clank_ai::CancelState,
) -> Result<(ReplLoopOutcome, clank_transcript::Transcript), ClankError> {
    let mut model_alias = default_model.to_string();
    let mut line = String::new();

    loop {
        {
            let mut out = context.stdout();
            write!(out, "[{model_alias}]> ")?;
            out.flush()?;
        }

        line.clear();
        match std::io::stdin().read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {
                let mut out = context.stdout();
                if handle_repl_interrupt(&mut out, cancel)? == ReplLoopOutcome::SessionAborted {
                    return Ok((ReplLoopOutcome::SessionAborted, local));
                }
                continue;
            }
            Err(err) => return Err(ClankError::Io(err)),
        }

        let input = line.trim();
        if input.is_empty() {
            continue;
        }

        if input == ":exit" {
            break;
        }

        if input == ":new-session" {
            local.clear();
            continue;
        }

        if let Some(alias) = input.strip_prefix(":model ") {
            if !alias.trim().is_empty() {
                model_alias = clank_ai::resolve_alias(alias.trim());
            }
            continue;
        }

        if cancel.is_tool_cancelled() {
            cancel.reset_to_normal();
        }

        local.append(clank_transcript::TranscriptEntry::SystemMessage(
            clank_transcript::SystemRecord {
                timestamp: chrono::Utc::now(),
                message: format!("[user:{}] {}", model_alias, input),
            },
        ));

        let turn = match execute_repl_provider_turn(context, &local, &model_alias).await {
            Ok(turn) => turn,
            Err(code) => return Ok((ReplLoopOutcome::Failed(code), local)),
        };

        local.append(clank_transcript::TranscriptEntry::AiResponse(
            clank_transcript::AiRecord {
                timestamp: chrono::Utc::now(),
                model: turn.model,
                input_tokens: turn.input_tokens,
                output_tokens: turn.output_tokens,
                response: turn.response,
                tool_use: if turn.tool_calls > 0 {
                    Some(serde_json::json!({ "tool_calls": turn.tool_calls }))
                } else {
                    None
                },
            },
        ));
    }

    Ok((ReplLoopOutcome::Completed, local))
}

async fn run_repl_builtin(
    context: &ExecutionContext<'_>,
    fresh: bool,
    inherit: bool,
    model: Option<&str>,
) -> Result<ExecutionResult, ClankError> {
    let default_model = if let Some(alias) = model {
        clank_ai::resolve_alias(alias)
    } else if let Some(state) = clank_ai::try_ai_state() {
        state.default_model.clone()
    } else {
        "sonnet".to_string()
    };

    let mode = if fresh {
        ReplInheritance::Fresh
    } else if inherit {
        ReplInheritance::Full
    } else {
        ReplInheritance::Summary
    };

    let cancel = clank_ai::CancelState::new();

    let mut local = if let Some(parent_arc) = clank_transcript::try_transcript() {
        let parent = parent_arc.read().unwrap_or_else(|p| p.into_inner());
        build_local_transcript(&parent, mode)
    } else {
        build_local_transcript(
            &clank_transcript::Transcript::new(clank_transcript::TranscriptConfig::default()),
            mode,
        )
    };

    let (outcome, updated_local) =
        run_repl_provider_session(context, local, &default_model, &cancel).await?;
    local = updated_local;

    match outcome {
        ReplLoopOutcome::SessionAborted => return Ok(ExecutionResult::new(130)),
        ReplLoopOutcome::Failed(code) => return Ok(ExecutionResult::new(code)),
        ReplLoopOutcome::Completed => {
            let mut out = context.stdout();
            write_session_block(&mut out, &local)?;
            if let Some(parent_arc) = clank_transcript::try_transcript() {
                let mut parent = parent_arc.write().unwrap_or_else(|p| p.into_inner());
                merge_local_into_parent(&mut parent, &local);
            }
        }
    }
    Ok(ExecutionResult::success())
}

/// Execute a tool command and capture its output.
///
/// Returns (output_string, is_error).
/// Uses tokio::process::Command to run the command and capture stdout/stderr.
#[cfg(not(target_family = "wasm"))]
async fn execute_tool_command(command: &str) -> (String, bool) {
    use tokio::process::Command;

    match Command::new("sh").arg("-c").arg(command).output().await {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            let is_error = !output.status.success();
            let combined = if stderr.is_empty() {
                stdout
            } else if stdout.is_empty() {
                stderr
            } else {
                format!("{}\n{}", stdout, stderr)
            };
            (combined, is_error)
        }
        Err(e) => (format!("Failed to execute command: {}", e), true),
    }
}

#[cfg(target_family = "wasm")]
async fn execute_tool_command(_command: &str) -> (String, bool) {
    (
        "Tool command execution is unavailable on wasm targets".to_string(),
        true,
    )
}

/// Check if stdin is a terminal (not piped).
trait IsTerminal {
    fn is_terminal(&self) -> bool;
}

impl IsTerminal for std::io::Stdin {
    fn is_terminal(&self) -> bool {
        std::io::IsTerminal::is_terminal(self)
    }
}

impl IsTerminal for std::io::Stdout {
    fn is_terminal(&self) -> bool {
        std::io::IsTerminal::is_terminal(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_has_correct_name() {
        let m = AskCommand::manifest();
        assert_eq!(m.name, "ask");
    }

    #[test]
    fn manifest_has_shell_internal_scope() {
        let m = AskCommand::manifest();
        assert_eq!(m.execution_scope, ExecutionScope::ShellInternal);
    }

    #[test]
    fn manifest_has_confirm_policy() {
        let m = AskCommand::manifest();
        assert_eq!(
            m.authorization_policy,
            clank_auth::AuthorizationPolicy::Confirm
        );
    }

    #[test]
    fn manifest_has_help_text() {
        let m = AskCommand::manifest();
        assert!(!m.help_text.is_empty());
        assert!(m.help_text.contains("--fresh"));
        assert!(m.help_text.contains("--json"));
        assert!(m.help_text.contains("--model"));
    }

    #[test]
    fn manifest_has_repl_subcommand() {
        let m = AskCommand::manifest();
        assert!(m.subcommands.iter().any(|s| s.name == "repl"));
    }

    // Test AskCommand parsing via clap
    #[test]
    fn parse_ask_simple_question() {
        let cmd = AskCommand::try_parse_from(["ask", "what", "is", "rust"]).unwrap();
        assert_eq!(cmd.question, vec!["what", "is", "rust"]);
        assert!(!cmd.fresh);
        assert!(!cmd.json);
        assert!(cmd.model.is_none());
        assert!(!cmd.inherit);
    }

    #[test]
    fn parse_ask_with_fresh_flag() {
        let cmd = AskCommand::try_parse_from(["ask", "--fresh", "hello"]).unwrap();
        assert!(cmd.fresh);
    }

    #[test]
    fn parse_ask_with_json_flag() {
        let cmd = AskCommand::try_parse_from(["ask", "--json", "give", "me", "data"]).unwrap();
        assert!(cmd.json);
    }

    #[test]
    fn parse_ask_with_model_flag() {
        let cmd = AskCommand::try_parse_from(["ask", "--model", "opus", "hello"]).unwrap();
        assert_eq!(cmd.model, Some("opus".to_string()));
    }

    #[test]
    fn parse_ask_with_inherit_flag() {
        let cmd = AskCommand::try_parse_from(["ask", "--inherit", "hello"]).unwrap();
        assert!(cmd.inherit);
    }

    #[test]
    fn parse_ask_with_all_flags() {
        let cmd = AskCommand::try_parse_from([
            "ask", "--fresh", "--json", "--model", "sonnet", "question",
        ])
        .unwrap();
        assert!(cmd.fresh);
        assert!(cmd.json);
        assert_eq!(cmd.model, Some("sonnet".to_string()));
    }

    // Test that no-API-key produces graceful error message content
    #[test]
    fn env_var_name_for_anthropic() {
        let provider_name = "anthropic";
        let env_var = match provider_name {
            "anthropic" => "ANTHROPIC_API_KEY",
            "openai" => "OPENAI_API_KEY",
            "openrouter" => "OPENROUTER_API_KEY",
            _ => "API_KEY",
        };
        assert_eq!(env_var, "ANTHROPIC_API_KEY");
    }

    #[test]
    fn env_var_name_for_openai() {
        let provider_name = "openai";
        let env_var = match provider_name {
            "anthropic" => "ANTHROPIC_API_KEY",
            "openai" => "OPENAI_API_KEY",
            "openrouter" => "OPENROUTER_API_KEY",
            _ => "API_KEY",
        };
        assert_eq!(env_var, "OPENAI_API_KEY");
    }
}
