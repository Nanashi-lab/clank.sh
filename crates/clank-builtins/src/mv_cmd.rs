use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_auth::AuthorizationPolicy;
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Move (rename) files and directories.
#[derive(Parser, Debug)]
#[command(name = "mv", disable_help_flag = true)]
pub struct MvCommand {
    /// Source and destination paths.
    #[arg(trailing_var_arg = true, required = true)]
    args: Vec<String>,
}

impl ManifestProvider for MvCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("mv", "Move or rename files and directories");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.authorization_policy = AuthorizationPolicy::Confirm;
        m.help_text =
            "Move SOURCE to DEST.\nErrors if source or destination is a read-only VFS path."
                .to_string();
        m
    }
}

impl builtins::Command for MvCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        if self.args.len() < 2 {
            writeln!(context.stderr(), "mv: missing destination operand")?;
            return Ok(ExecutionResult::new(1));
        }

        let dest = resolve_path(self.args.last().unwrap());
        let sources: Vec<String> = self.args[..self.args.len() - 1]
            .iter()
            .map(|s| resolve_path(s))
            .collect();

        if let Some(vfs) = clank_vfs::try_vfs() {
            for src in &sources {
                if vfs.is_virtual_path(src) {
                    writeln!(context.stderr(), "mv: cannot move virtual path: {src}")?;
                    return Ok(ExecutionResult::new(1));
                }
            }
            if vfs.is_virtual_path(&dest) {
                writeln!(context.stderr(), "mv: cannot move to virtual path: {dest}")?;
                return Ok(ExecutionResult::new(1));
            }
        }

        for src in &sources {
            let src_path = std::path::Path::new(src);
            let dest_path = std::path::Path::new(&dest);
            let target = if dest_path.is_dir() {
                dest_path.join(src_path.file_name().unwrap_or_default())
            } else {
                dest_path.to_path_buf()
            };
            if let Err(e) = std::fs::rename(src_path, &target) {
                writeln!(context.stderr(), "mv: {src}: {e}")?;
                return Ok(ExecutionResult::new(1));
            }
        }
        Ok(ExecutionResult::success())
    }
}
