use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// Describe a command's type and metadata.
#[derive(Parser, Debug)]
#[command(name = "type", disable_help_flag = true)]
pub struct TypeCommand {
    /// Print only the type word (alias, function, builtin, file).
    #[arg(short = 't')]
    type_only: bool,

    /// Show all matches across resolution chain.
    #[arg(short = 'a')]
    all: bool,

    /// Command name to look up.
    name: String,
}

impl ManifestProvider for TypeCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("type", "Describe a command type");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Show how a command name would be interpreted.\nFlags: -t (type word only), -a (show all matches)."
                .to_string();
        m
    }
}

impl builtins::Command for TypeCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let mut found = false;

        // Check builtins via ManifestRegistry
        if let Some(reg) = clank_manifest::try_registry() {
            let guard = reg.read().unwrap_or_else(|p| p.into_inner());
            if let Some(manifest) = guard.get(&self.name) {
                found = true;
                if self.type_only {
                    writeln!(context.stdout(), "builtin")?;
                } else {
                    writeln!(context.stdout(), "{} is a shell builtin", self.name)?;
                    writeln!(context.stdout(), "  Synopsis: {}", manifest.synopsis)?;
                    writeln!(context.stdout(), "  Scope: {:?}", manifest.execution_scope)?;
                    writeln!(
                        context.stdout(),
                        "  Authorization: {:?}",
                        manifest.authorization_policy
                    )?;
                }
                if !self.all {
                    return Ok(ExecutionResult::success());
                }
            }
        }

        // Check $PATH for file-backed commands
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in path_var.split(':') {
                let candidate = format!("{dir}/{}", self.name);
                let exists = if let Some(vfs) = clank_vfs::try_vfs() {
                    if vfs.is_virtual_path(&candidate) {
                        vfs.stat(&candidate).is_ok()
                    } else {
                        std::path::Path::new(&candidate).is_file()
                    }
                } else {
                    std::path::Path::new(&candidate).is_file()
                };

                if exists {
                    found = true;
                    if self.type_only {
                        writeln!(context.stdout(), "file")?;
                    } else {
                        writeln!(context.stdout(), "{} is {candidate}", self.name)?;
                    }
                    if !self.all {
                        return Ok(ExecutionResult::success());
                    }
                    break; // Only show first $PATH match
                }
            }
        }

        if found {
            Ok(ExecutionResult::success())
        } else {
            writeln!(context.stderr(), "type: {}: not found", self.name)?;
            Ok(ExecutionResult::new(1))
        }
    }
}
