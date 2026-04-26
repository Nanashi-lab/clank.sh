use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Create files or update timestamps.
#[derive(Parser, Debug)]
#[command(name = "touch", disable_help_flag = true)]
pub struct TouchCommand {
    /// Files to create or update.
    #[arg(trailing_var_arg = true, required = true)]
    paths: Vec<String>,
}

impl ManifestProvider for TouchCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("touch", "Create files or update timestamps");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Create empty files if they do not exist, or update modification time.\nErrors on read-only VFS paths.".to_string();
        m
    }
}

impl builtins::Command for TouchCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        for path_arg in &self.paths {
            let abs = resolve_path(path_arg);

            if let Some(vfs) = clank_vfs::try_vfs()
                && vfs.is_virtual_path(&abs)
            {
                writeln!(context.stderr(), "touch: cannot touch virtual path: {abs}")?;
                return Ok(ExecutionResult::new(1));
            }

            let p = std::path::Path::new(&abs);
            if !p.exists() {
                // Create parent dirs if needed, then create file
                if let Some(parent) = p.parent()
                    && !parent.exists()
                {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::File::create(p) {
                    writeln!(context.stderr(), "touch: {abs}: {e}")?;
                    return Ok(ExecutionResult::new(1));
                }
            } else {
                // Update modification time by opening and closing
                if let Err(e) = std::fs::File::options().write(true).open(p) {
                    writeln!(context.stderr(), "touch: {abs}: {e}")?;
                    return Ok(ExecutionResult::new(1));
                }
            }
        }
        Ok(ExecutionResult::success())
    }
}
