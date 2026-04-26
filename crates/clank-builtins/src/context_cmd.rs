use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// The context builtin for managing the transcript.
#[derive(Parser, Debug)]
#[command(name = "context", disable_help_flag = true)]
pub struct ContextCommand {
    #[command(subcommand)]
    pub subcommand: ContextSubcommand,
}

/// Subcommands for the context builtin.
#[derive(Parser, Debug)]
pub enum ContextSubcommand {
    /// Print the transcript entries.
    Show,
    /// Clear all transcript entries.
    Clear,
    /// Remove the oldest N entries.
    Trim {
        /// Number of oldest entries to remove.
        n: usize,
    },
    /// Print transcript statistics without mutating.
    Summarize,
}

impl ManifestProvider for ContextCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("context", "Manage the transcript context window");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "View, clear, trim, or summarize the shell transcript.".to_string();
        m = m
            .with_subcommand(CommandManifest::builder(
                "show",
                "Print the transcript entries",
            ))
            .with_subcommand(CommandManifest::builder(
                "clear",
                "Clear all transcript entries",
            ))
            .with_subcommand(CommandManifest::builder(
                "trim",
                "Remove the oldest N entries",
            ))
            .with_subcommand(CommandManifest::builder(
                "summarize",
                "Print transcript statistics",
            ));
        m
    }
}

impl builtins::Command for ContextCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        match &self.subcommand {
            ContextSubcommand::Show => {
                let tx = clank_transcript::transcript();
                let guard = tx.read().unwrap_or_else(|p| p.into_inner());
                let output = clank_transcript::format_transcript(guard.entries());
                if !output.is_empty() {
                    writeln!(context.stdout(), "{}", output)?;
                }
                Ok(ExecutionResult::success())
            }
            ContextSubcommand::Clear => {
                let tx = clank_transcript::transcript();
                let mut guard = tx.write().unwrap_or_else(|p| p.into_inner());
                guard.clear();
                writeln!(context.stdout(), "Transcript cleared.")?;
                Ok(ExecutionResult::success())
            }
            ContextSubcommand::Trim { n } => {
                let tx = clank_transcript::transcript();
                let mut guard = tx.write().unwrap_or_else(|p| p.into_inner());
                guard.trim(*n);
                writeln!(context.stdout(), "Trimmed {} entries.", n)?;
                Ok(ExecutionResult::success())
            }
            ContextSubcommand::Summarize => {
                let tx = clank_transcript::transcript();
                let guard = tx.read().unwrap_or_else(|p| p.into_inner());
                let stats = guard.summarize_stats();

                writeln!(context.stdout(), "Transcript Summary:")?;
                writeln!(context.stdout(), "  Entries: {}", stats.entry_count)?;

                if let Some((start, end)) = stats.time_span {
                    let duration = end - start;
                    let total_secs = duration.num_seconds();
                    let mins = total_secs / 60;
                    let secs = total_secs % 60;
                    writeln!(
                        context.stdout(),
                        "  Time span: {} - {} ({}m {}s)",
                        start.format("%H:%M:%S"),
                        end.format("%H:%M:%S"),
                        mins,
                        secs,
                    )?;
                }

                writeln!(
                    context.stdout(),
                    "  Unique commands: {}",
                    stats.unique_commands.len()
                )?;
                writeln!(context.stdout(), "  Errors: {}", stats.error_count)?;

                if !stats.last_5_commands.is_empty() {
                    writeln!(context.stdout(), "  Last 5 commands:")?;
                    for cmd in &stats.last_5_commands {
                        writeln!(context.stdout(), "    $ {}", cmd)?;
                    }
                }

                Ok(ExecutionResult::success())
            }
        }
    }
}
