use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::jobs_cmd::{parse_job_selector, resolve_selector, sorted_jobs};

#[derive(Parser, Debug)]
#[command(name = "wait", disable_help_flag = true)]
pub struct WaitCommand {
    #[arg(trailing_var_arg = true)]
    target: Vec<String>,
}

impl ManifestProvider for WaitCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("wait", "Wait for background job completion");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Usage: wait [pid|%job]\n\nWithout args: waits for all background jobs.".to_string();
        m
    }
}

impl builtins::Command for WaitCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let table = clank_process::process_table();
        let mut guard = table.write().await;

        if self.target.is_empty() {
            let pids: Vec<_> = sorted_jobs(&guard).into_iter().map(|e| e.pid).collect();
            for pid in pids {
                guard.transition_to_zombie(pid, clank_process::ExitCode::Success);
            }
            return Ok(ExecutionResult::success());
        }

        let selector = match parse_job_selector(&self.target[0]) {
            Ok(v) => v,
            Err(e) => {
                writeln!(context.stderr(), "wait: {e}")?;
                return Ok(ExecutionResult::new(1));
            }
        };
        let pid = match resolve_selector(&guard, selector) {
            Ok(pid) => pid,
            Err(e) => {
                writeln!(context.stderr(), "wait: {e}")?;
                return Ok(ExecutionResult::new(1));
            }
        };

        guard.transition_to_zombie(pid, clank_process::ExitCode::Success);
        Ok(ExecutionResult::success())
    }
}
