use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_auth::AuthorizationPolicy;
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::jobs_cmd::{parse_job_selector, resolve_selector};

/// Send a signal to a process (transitions to Zombie state).
#[derive(Parser, Debug)]
#[command(name = "kill", disable_help_flag = true)]
pub struct KillCommand {
    /// Process IDs to kill.
    #[arg(trailing_var_arg = true, required = true)]
    pids: Vec<String>,
}

impl ManifestProvider for KillCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("kill", "Send a signal to a process");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.authorization_policy = AuthorizationPolicy::Confirm;
        m.help_text =
            "Terminate processes by PID. Transitions process to Zombie state.".to_string();
        m
    }
}

impl builtins::Command for KillCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let table = clank_process::process_table();
        let mut guard = table.write().await;

        for target in &self.pids {
            let pid = if target.starts_with('%') {
                let selector = match parse_job_selector(target) {
                    Ok(v) => v,
                    Err(e) => {
                        writeln!(context.stderr(), "kill: {e}")?;
                        return Ok(ExecutionResult::new(1));
                    }
                };
                match resolve_selector(&guard, selector) {
                    Ok(pid) => pid,
                    Err(e) => {
                        writeln!(context.stderr(), "kill: {e}")?;
                        return Ok(ExecutionResult::new(1));
                    }
                }
            } else {
                let pid_val: u32 = match target.parse() {
                    Ok(v) => v,
                    Err(_) => {
                        writeln!(context.stderr(), "kill: {target}: invalid process id")?;
                        return Ok(ExecutionResult::new(1));
                    }
                };
                clank_process::Pid(pid_val)
            };

            if guard.get(pid).is_some() {
                guard.kill(pid);
            } else {
                writeln!(context.stderr(), "kill: ({}) - No such process", pid.0)?;
                return Ok(ExecutionResult::new(1));
            }
        }
        Ok(ExecutionResult::success())
    }
}
