use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// Display manual page for a command.
#[derive(Parser, Debug)]
#[command(name = "man", disable_help_flag = true)]
pub struct ManCommand {
    /// Command name.
    name: String,

    /// Optional subcommand name.
    subcommand: Option<String>,
}

impl ManifestProvider for ManCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("man", "Display command manual pages");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Display extended man-page-style documentation from command manifests.\nUse `man <command> <subcommand>` for subcommand docs."
                .to_string();
        m
    }
}

impl builtins::Command for ManCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let reg = match clank_manifest::try_registry() {
            Some(r) => r,
            None => {
                writeln!(context.stderr(), "man: manifest registry not initialized")?;
                return Ok(ExecutionResult::new(1));
            }
        };

        let guard = reg.read().unwrap_or_else(|p| p.into_inner());

        if let Some(sub_name) = &self.subcommand {
            // Look up subcommand manifest
            match guard.get_subcommand(&self.name, sub_name) {
                Some(manifest) => {
                    let man_text = clank_manifest::generate_man(manifest);
                    write!(context.stdout(), "{man_text}")?;
                    Ok(ExecutionResult::success())
                }
                None => {
                    writeln!(
                        context.stderr(),
                        "No manual entry for {} {}",
                        self.name,
                        sub_name
                    )?;
                    Ok(ExecutionResult::new(1))
                }
            }
        } else {
            match guard.get(&self.name) {
                Some(manifest) => {
                    let man_text = clank_manifest::generate_man(manifest);
                    write!(context.stdout(), "{man_text}")?;
                    Ok(ExecutionResult::success())
                }
                None => {
                    writeln!(context.stderr(), "No manual entry for {}", self.name)?;
                    Ok(ExecutionResult::new(1))
                }
            }
        }
    }
}
