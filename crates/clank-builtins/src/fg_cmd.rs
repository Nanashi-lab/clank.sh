use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::jobs_cmd::{JobSelector, parse_job_selector, resolve_selector};

#[derive(Parser, Debug)]
#[command(name = "fg", disable_help_flag = true)]
pub struct FgCommand {
    #[arg(trailing_var_arg = true)]
    target: Vec<String>,
}

impl ManifestProvider for FgCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("fg", "Move job to foreground");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Usage: fg [%job|pid]\n\nBring a background job to the foreground (default: %+)."
                .to_string();
        m
    }
}

impl builtins::Command for FgCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let selector = if let Some(raw) = self.target.first() {
            match parse_job_selector(raw) {
                Ok(v) => v,
                Err(e) => {
                    writeln!(context.stderr(), "fg: {e}")?;
                    return Ok(ExecutionResult::new(1));
                }
            }
        } else {
            JobSelector::Current
        };

        let table = clank_process::process_table();
        let mut guard = table.write().await;
        let pid = match resolve_selector(&guard, selector) {
            Ok(pid) => pid,
            Err(e) => {
                writeln!(context.stderr(), "fg: {e}")?;
                return Ok(ExecutionResult::new(1));
            }
        };

        if let Some(entry) = guard.get_mut(pid) {
            entry.state = clank_process::ProcessState::Running;
        }
        guard.transition_to_zombie(pid, clank_process::ExitCode::Success);
        Ok(ExecutionResult::success())
    }
}
