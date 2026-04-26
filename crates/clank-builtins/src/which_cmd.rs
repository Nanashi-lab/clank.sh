use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// Locate a command by searching $PATH.
#[derive(Parser, Debug)]
#[command(name = "which", disable_help_flag = true)]
pub struct WhichCommand {
    /// Command name to locate.
    name: String,
}

impl ManifestProvider for WhichCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("which", "Locate a command in PATH");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Search $PATH for a file-backed command. Returns nothing for builtins.".to_string();
        m
    }
}

impl builtins::Command for WhichCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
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
                    writeln!(context.stdout(), "{candidate}")?;
                    return Ok(ExecutionResult::success());
                }
            }
        }
        // Not found -- exit 1, print nothing
        Ok(ExecutionResult::new(1))
    }
}
