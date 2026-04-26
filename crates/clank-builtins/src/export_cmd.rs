use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// Check if a string is a valid shell variable name: [a-zA-Z_][a-zA-Z0-9_]*
fn is_valid_var_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Custom export builtin with `--secret` flag support.
///
/// `export --secret KEY=VALUE` stores KEY in the secret map (never in regular env).
/// `export --secret` (no args) prints the count of secret variables.
/// `export KEY=VALUE` (no --secret) delegates to brush-core's normal export.
#[derive(Parser, Debug)]
#[command(name = "export", disable_help_flag = true)]
pub struct ExportCommand {
    /// Store the variable in the secret map instead of regular env.
    #[arg(long)]
    secret: bool,

    /// Arguments (KEY=VALUE pairs or variable names).
    #[arg(trailing_var_arg = true)]
    args: Vec<String>,
}

impl ManifestProvider for ExportCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("export", "Set or export environment variables");
        m.execution_scope = ExecutionScope::ParentShell;
        m.help_text = "Export variables to the environment.\nUse --secret to store in the secret map instead of regular env.".to_string();
        m
    }
}

impl builtins::Command for ExportCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        if self.secret {
            let auth = match clank_auth::try_auth() {
                Some(a) => a,
                None => {
                    writeln!(context.stderr(), "export: auth system not initialized")?;
                    return Ok(ExecutionResult::new(1));
                }
            };

            if self.args.is_empty() {
                // Show count only -- even names are considered information leakage
                let count = {
                    let guard = auth.read().unwrap_or_else(|p| p.into_inner());
                    guard.secrets.count()
                };
                writeln!(context.stdout(), "{count} secret variables set")?;
                return Ok(ExecutionResult::success());
            }

            // Parse each arg as KEY=VALUE and store in secret map
            let mut guard = auth.write().unwrap_or_else(|p| p.into_inner());
            for arg in &self.args {
                if let Some((key, value)) = arg.split_once('=') {
                    if key.is_empty() || !is_valid_var_name(key) {
                        writeln!(context.stderr(), "export: `{key}`: not a valid identifier")?;
                        return Ok(ExecutionResult::new(1));
                    }
                    guard.secrets.set(key.to_string(), value.to_string());
                } else {
                    // bare name without = -- export --secret KEY is an error
                    writeln!(
                        context.stderr(),
                        "export: --secret requires KEY=VALUE format"
                    )?;
                    return Ok(ExecutionResult::new(1));
                }
            }
            Ok(ExecutionResult::success())
        } else {
            // Delegate to brush-core's normal export
            // Use the shell env API directly to set exported variables
            for arg in &self.args {
                if let Some((key, value)) = arg.split_once('=') {
                    context
                        .shell
                        .env
                        .update_or_add(
                            key,
                            brush_core::variables::ShellValueLiteral::Scalar(value.to_string()),
                            |_| Ok(()),
                            brush_core::env::EnvironmentLookup::Anywhere,
                            brush_core::env::EnvironmentScope::Global,
                        )
                        .map_err(ClankError::Shell)?;
                } else {
                    // Export existing variable (mark as exported)
                    // Delegate to builtin export by running through shell
                    let cmd = format!("builtin export {arg}");
                    context.shell.run_string(&cmd, &Default::default()).await?;
                }
            }
            Ok(ExecutionResult::success())
        }
    }
}
