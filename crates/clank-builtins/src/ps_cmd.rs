use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// The ps builtin: display process table entries.
///
/// Shows PID, STATE (single char), and COMMAND columns for all entries
/// in the clank synthetic process table.
#[derive(Parser, Debug)]
#[command(name = "ps", disable_help_flag = true)]
pub struct PsCommand {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PsMode {
    Default,
    Aux,
    Ef,
}

pub fn parse_mode(args: &[String]) -> Result<PsMode, String> {
    if args.is_empty() {
        return Ok(PsMode::Default);
    }

    if args.len() == 1 {
        return match args[0].as_str() {
            "aux" => Ok(PsMode::Aux),
            "-ef" => Ok(PsMode::Ef),
            other => Err(format!("unsupported option: {other}")),
        };
    }

    Err("too many arguments".to_string())
}

pub fn render_process_table(entries: &[clank_process::ProcessEntry], mode: PsMode) -> Vec<String> {
    let mut rows: Vec<_> = entries.to_vec();
    rows.sort_by_key(|e| e.pid);

    let mut lines = Vec::new();
    match mode {
        PsMode::Default => {
            lines.push("  PID  PPID S COMMAND".to_string());
            for entry in rows {
                lines.push(format!(
                    "{:>5} {:>5} {} {}",
                    entry.pid,
                    entry.ppid,
                    entry.state.as_char(),
                    entry.command
                ));
            }
        }
        PsMode::Aux => {
            lines.push("USER PID PPID %CPU %MEM VSZ RSS TTY STAT START TIME COMMAND".to_string());
            for entry in rows {
                lines.push(format!(
                    "- {} {} - - - - - {} - - {}",
                    entry.pid,
                    entry.ppid,
                    entry.state.as_char(),
                    entry.command
                ));
            }
        }
        PsMode::Ef => {
            lines.push("UID PID PPID C STIME TTY TIME CMD".to_string());
            for entry in rows {
                lines.push(format!(
                    "- {} {} - - - {} {}",
                    entry.pid,
                    entry.ppid,
                    entry.state.as_char(),
                    entry.command
                ));
            }
        }
    }

    lines
}

impl ManifestProvider for PsCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("ps", "Display process table entries");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Show process entries. Supports default, `ps aux`, and `ps -ef` views.".to_string();
        m
    }
}

impl builtins::Command for PsCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let mode = match parse_mode(&self.args) {
            Ok(mode) => mode,
            Err(e) => {
                writeln!(context.stderr(), "ps: {e}")?;
                return Ok(ExecutionResult::new(1));
            }
        };

        let table = clank_process::process_table();
        let guard = table.read().await;
        let entries: Vec<_> = guard.list().cloned().collect();

        for line in render_process_table(&entries, mode) {
            writeln!(context.stdout(), "{line}")?;
        }

        Ok(ExecutionResult::success())
    }
}
