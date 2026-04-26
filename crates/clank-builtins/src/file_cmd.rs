use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Determine file type.
#[derive(Parser, Debug)]
#[command(name = "file", disable_help_flag = true)]
pub struct FileCommand {
    /// File to inspect.
    file: String,
}

impl ManifestProvider for FileCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("file", "Determine file type");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Report file type heuristic (directory, regular file, symlink, VFS virtual file)."
                .to_string();
        m
    }
}

impl builtins::Command for FileCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let abs = resolve_path(&self.file);

        if let Some(vfs) = clank_vfs::try_vfs()
            && vfs.is_virtual_path(&abs)
        {
            return match vfs.stat(&abs) {
                Ok(meta) => {
                    let ftype = if meta.is_dir {
                        "directory (VFS virtual)"
                    } else {
                        "regular file (VFS virtual)"
                    };
                    writeln!(context.stdout(), "{abs}: {ftype}")?;
                    Ok(ExecutionResult::success())
                }
                Err(e) => {
                    writeln!(context.stderr(), "file: {abs}: {e}")?;
                    Ok(ExecutionResult::new(1))
                }
            };
        }

        let p = std::path::Path::new(&abs);
        if !p.exists() {
            writeln!(context.stderr(), "file: {abs}: No such file or directory")?;
            return Ok(ExecutionResult::new(1));
        }

        let ftype = if p.is_symlink() {
            "symbolic link"
        } else if p.is_dir() {
            "directory"
        } else {
            "regular file"
        };
        writeln!(context.stdout(), "{abs}: {ftype}")?;
        Ok(ExecutionResult::success())
    }
}
