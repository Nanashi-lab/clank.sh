use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// Suspend execution for a specified duration.
#[derive(Parser, Debug)]
#[command(name = "sleep", disable_help_flag = true)]
pub struct SleepCommand {
    /// Number of seconds to sleep.
    seconds: f64,
}

impl ManifestProvider for SleepCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("sleep", "Suspend execution for an interval");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Pause for NUMBER seconds.".to_string();
        m
    }
}

impl builtins::Command for SleepCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        if self.seconds < 0.0 {
            writeln!(context.stderr(), "sleep: invalid time interval")?;
            return Ok(ExecutionResult::new(1));
        }
        let duration = std::time::Duration::from_secs_f64(self.seconds);
        tokio::time::sleep(duration).await;
        Ok(ExecutionResult::success())
    }
}
