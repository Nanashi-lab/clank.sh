use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_auth::AuthorizationPolicy;
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Copy files and directories.
#[derive(Parser, Debug)]
#[command(name = "cp", disable_help_flag = true)]
pub struct CpCommand {
    /// Copy directories recursively.
    #[arg(short = 'r', short_alias = 'R')]
    recursive: bool,

    /// Source and destination paths.
    #[arg(trailing_var_arg = true, required = true)]
    args: Vec<String>,
}

impl ManifestProvider for CpCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("cp", "Copy files and directories");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.authorization_policy = AuthorizationPolicy::Confirm;
        m.help_text =
            "Copy SOURCE to DEST. Use -r for directories.\nErrors on read-only VFS paths."
                .to_string();
        m
    }
}

impl builtins::Command for CpCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        if self.args.len() < 2 {
            writeln!(context.stderr(), "cp: missing destination operand")?;
            return Ok(ExecutionResult::new(1));
        }

        let dest = resolve_path(self.args.last().unwrap());
        let sources: Vec<String> = self.args[..self.args.len() - 1]
            .iter()
            .map(|s| resolve_path(s))
            .collect();

        // Check if dest is a read-only VFS path
        if let Some(vfs) = clank_vfs::try_vfs()
            && vfs.is_virtual_path(&dest)
        {
            // VFS write will fail for read-only virtual paths
            writeln!(context.stderr(), "cp: cannot write to virtual path: {dest}")?;
            return Ok(ExecutionResult::new(1));
        }

        for src in &sources {
            let src_path = std::path::Path::new(src);
            let dest_path = std::path::Path::new(&dest);

            if src_path.is_dir() {
                if !self.recursive {
                    writeln!(
                        context.stderr(),
                        "cp: -r not specified; omitting directory '{src}'"
                    )?;
                    return Ok(ExecutionResult::new(1));
                }
                let target = if dest_path.is_dir() {
                    dest_path.join(src_path.file_name().unwrap_or_default())
                } else {
                    dest_path.to_path_buf()
                };
                if let Err(e) = copy_dir_recursive(src_path, &target) {
                    writeln!(context.stderr(), "cp: {e}")?;
                    return Ok(ExecutionResult::new(1));
                }
            } else {
                let target = if dest_path.is_dir() {
                    dest_path.join(src_path.file_name().unwrap_or_default())
                } else {
                    dest_path.to_path_buf()
                };
                if let Err(e) = std::fs::copy(src_path, &target) {
                    writeln!(context.stderr(), "cp: {src}: {e}")?;
                    return Ok(ExecutionResult::new(1));
                }
            }
        }
        Ok(ExecutionResult::success())
    }
}

fn copy_dir_recursive(src: &std::path::Path, dest: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let target = dest.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
