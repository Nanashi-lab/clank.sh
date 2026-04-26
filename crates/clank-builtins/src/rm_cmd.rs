use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_auth::AuthorizationPolicy;
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Remove files or directories.
#[derive(Parser, Debug)]
#[command(name = "rm", disable_help_flag = true)]
pub struct RmCommand {
    /// Remove directories and their contents recursively.
    #[arg(short = 'r', short_alias = 'R')]
    recursive: bool,

    /// Ignore nonexistent files and do not prompt.
    #[arg(short = 'f')]
    force: bool,

    /// Files or directories to remove.
    #[arg(trailing_var_arg = true, required = true)]
    paths: Vec<String>,
}

impl ManifestProvider for RmCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("rm", "Remove files or directories");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.authorization_policy = AuthorizationPolicy::Confirm;
        m.help_text =
            "Remove files. Use -r for directories, -f to force.\nErrors on read-only VFS paths."
                .to_string();
        m
    }
}

impl builtins::Command for RmCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        for path_arg in &self.paths {
            let abs = resolve_path(path_arg);

            if let Some(vfs) = clank_vfs::try_vfs()
                && vfs.is_virtual_path(&abs)
            {
                writeln!(context.stderr(), "rm: cannot remove virtual path: {abs}")?;
                return Ok(ExecutionResult::new(1));
            }

            let p = std::path::Path::new(&abs);
            if p.is_dir() {
                if !self.recursive {
                    writeln!(
                        context.stderr(),
                        "rm: cannot remove '{abs}': Is a directory"
                    )?;
                    return Ok(ExecutionResult::new(1));
                }
                if let Err(e) = std::fs::remove_dir_all(p)
                    && !self.force
                {
                    writeln!(context.stderr(), "rm: {abs}: {e}")?;
                    return Ok(ExecutionResult::new(1));
                }
            } else if let Err(e) = std::fs::remove_file(p)
                && !self.force
            {
                writeln!(context.stderr(), "rm: {abs}: {e}")?;
                return Ok(ExecutionResult::new(1));
            }
        }
        Ok(ExecutionResult::success())
    }
}
