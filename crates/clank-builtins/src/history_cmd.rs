use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

#[derive(Parser, Debug)]
#[command(name = "history", disable_help_flag = true)]
pub struct HistoryCommand {}

impl ManifestProvider for HistoryCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("history", "Display command history");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Usage: history\n\nPrint indexed command history for !! and !n recall.".to_string();
        m
    }
}

impl builtins::Command for HistoryCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        if let Some(transcript) = clank_transcript::try_transcript() {
            let tx = transcript.read().unwrap_or_else(|p| p.into_inner());
            let mut index = 1usize;
            for entry in tx.entries() {
                if let clank_transcript::TranscriptEntry::CommandOutput(record) = entry {
                    writeln!(context.stdout(), "{:>5}  {}", index, record.command)?;
                    index += 1;
                }
            }
        }
        Ok(ExecutionResult::success())
    }
}
