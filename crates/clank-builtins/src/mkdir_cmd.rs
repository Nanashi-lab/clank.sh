use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Create directories.
#[derive(Parser, Debug)]
#[command(name = "mkdir", disable_help_flag = true)]
pub struct MkdirCommand {
    /// Create parent directories as needed.
    #[arg(short = 'p')]
    parents: bool,

    /// Directories to create.
    #[arg(trailing_var_arg = true, required = true)]
    paths: Vec<String>,
}

impl ManifestProvider for MkdirCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("mkdir", "Create directories");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Create directories. Use -p to create parent directories.\nErrors on read-only VFS paths.".to_string();
        m
    }
}

impl builtins::Command for MkdirCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        for path_arg in &self.paths {
            let abs = resolve_path(path_arg);

            if let Some(vfs) = clank_vfs::try_vfs()
                && vfs.is_virtual_path(&abs)
            {
                writeln!(
                    context.stderr(),
                    "mkdir: cannot create virtual directory: {abs}"
                )?;
                return Ok(ExecutionResult::new(1));
            }

            let p = std::path::Path::new(&abs);
            let result = if self.parents {
                std::fs::create_dir_all(p)
            } else {
                std::fs::create_dir(p)
            };
            if let Err(e) = result {
                writeln!(context.stderr(), "mkdir: {abs}: {e}")?;
                return Ok(ExecutionResult::new(1));
            }
        }
        Ok(ExecutionResult::success())
    }
}
