use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;

use crate::clank_cmd::ClankError;

/// Custom unset builtin that removes from secret map when KEY is a secret.
///
/// For each argument: if the key exists in the secret store, removes it from there.
/// Otherwise, delegates to brush-core's normal unset to remove from regular env.
#[derive(Parser, Debug)]
#[command(name = "unset", disable_help_flag = true)]
pub struct UnsetCommand {
    /// Variable names to unset.
    #[arg(trailing_var_arg = true)]
    args: Vec<String>,
}

impl ManifestProvider for UnsetCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("unset", "Unset environment variables");
        m.execution_scope = ExecutionScope::ParentShell;
        m.help_text = "Remove variables from the environment or secret map.".to_string();
        m
    }
}

impl builtins::Command for UnsetCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let auth = clank_auth::try_auth();
        for arg in &self.args {
            let is_secret = auth.as_ref().is_some_and(|a| {
                let guard = a.read().unwrap_or_else(|p| p.into_inner());
                guard.secrets.contains_key(arg)
            });

            if is_secret {
                if let Some(ref a) = auth {
                    let mut guard = a.write().unwrap_or_else(|p| p.into_inner());
                    guard.secrets.remove(arg);
                }
            } else {
                // Delegate to brush-core's normal unset
                let cmd = format!("builtin unset {arg}");
                context.shell.run_string(&cmd, &Default::default()).await?;
            }
        }
        Ok(ExecutionResult::success())
    }
}
