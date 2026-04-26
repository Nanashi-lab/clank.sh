use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// Display environment variables.
#[derive(Parser, Debug)]
#[command(name = "env", disable_help_flag = true)]
pub struct EnvCommand {}

impl ManifestProvider for EnvCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("env", "Display environment variables");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Print all environment variables. Secret variables are filtered out.".to_string();
        m
    }
}

impl builtins::Command for EnvCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        // Get secret names to filter out
        let secret_names: std::collections::HashSet<String> =
            if let Some(auth) = clank_auth::try_auth() {
                let guard = auth.read().unwrap_or_else(|p| p.into_inner());
                guard
                    .secrets
                    .secret_names()
                    .map(|s| s.to_string())
                    .collect()
            } else {
                std::collections::HashSet::new()
            };

        let mut vars: Vec<(String, String)> = std::env::vars()
            .filter(|(k, _)| !secret_names.contains(k))
            .collect();
        vars.sort_by(|a, b| a.0.cmp(&b.0));

        for (key, value) in &vars {
            writeln!(context.stdout(), "{key}={value}")?;
        }
        Ok(ExecutionResult::success())
    }
}
