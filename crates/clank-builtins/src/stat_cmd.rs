use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Display file status information.
#[derive(Parser, Debug)]
#[command(name = "stat", disable_help_flag = true)]
pub struct StatCommand {
    /// File to stat.
    file: String,
}

impl ManifestProvider for StatCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("stat", "Display file status");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Display detailed information about a file (size, type, permissions).\nVFS-aware."
                .to_string();
        m
    }
}

impl builtins::Command for StatCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let abs = resolve_path(&self.file);

        if let Some(vfs) = clank_vfs::try_vfs()
            && vfs.is_virtual_path(&abs)
        {
            return match vfs.stat(&abs) {
                Ok(meta) => {
                    writeln!(context.stdout(), "  File: {abs}")?;
                    let ftype = if meta.is_dir {
                        "directory"
                    } else {
                        "regular file"
                    };
                    writeln!(context.stdout(), "  Type: {ftype}")?;
                    writeln!(context.stdout(), "  Size: {}", meta.size)?;
                    writeln!(context.stdout(), " Owner: {}", meta.owner)?;
                    writeln!(context.stdout(), " Perms: {}", meta.permissions)?;
                    Ok(ExecutionResult::success())
                }
                Err(e) => {
                    writeln!(context.stderr(), "stat: {abs}: {e}")?;
                    Ok(ExecutionResult::new(1))
                }
            };
        }

        // Real filesystem
        let p = std::path::Path::new(&abs);
        match p.metadata() {
            Ok(meta) => {
                writeln!(context.stdout(), "  File: {abs}")?;
                let ftype = if meta.is_dir() {
                    "directory"
                } else if meta.is_symlink() {
                    "symbolic link"
                } else {
                    "regular file"
                };
                writeln!(context.stdout(), "  Type: {ftype}")?;
                writeln!(context.stdout(), "  Size: {}", meta.len())?;
                Ok(ExecutionResult::success())
            }
            Err(e) => {
                writeln!(context.stderr(), "stat: {abs}: {e}")?;
                Ok(ExecutionResult::new(1))
            }
        }
    }
}
