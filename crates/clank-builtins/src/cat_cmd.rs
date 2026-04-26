use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// VFS-aware cat builtin: display file contents.
///
/// For virtual paths, reads from the VFS. For real paths under
/// passthrough directories (/home/, /tmp/), reads from the real filesystem.
#[derive(Parser, Debug)]
#[command(name = "cat", disable_help_flag = true)]
pub struct CatCommand {
    /// Files to concatenate and display.
    #[arg(trailing_var_arg = true)]
    paths: Vec<String>,
}

impl ManifestProvider for CatCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("cat", "Concatenate and display file contents");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Display file contents. Reads from stdin if no files given.\nSupports VFS virtual paths and real filesystem paths.".to_string();
        m
    }
}

impl builtins::Command for CatCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        if self.paths.is_empty() {
            // No paths: read from stdin (standard cat behavior).
            let mut stdin = context.stdin();
            let mut buf = Vec::new();
            use std::io::Read;
            if stdin.read_to_end(&mut buf).is_ok() && !buf.is_empty() {
                context.stdout().write_all(&buf)?;
            }
            return Ok(ExecutionResult::success());
        }

        let vfs = match clank_vfs::try_vfs() {
            Some(v) => v,
            None => {
                // VFS not initialized -- fall back to real FS for all paths.
                for path in &self.paths {
                    match std::fs::read(path) {
                        Ok(data) => {
                            context.stdout().write_all(&data)?;
                        }
                        Err(e) => {
                            writeln!(context.stderr(), "cat: {path}: {e}")?;
                            return Ok(ExecutionResult::new(1));
                        }
                    }
                }
                return Ok(ExecutionResult::success());
            }
        };

        for path in &self.paths {
            let abs_path = resolve_path(path);

            if vfs.is_virtual_path(&abs_path) {
                match vfs.read(&abs_path) {
                    Ok(data) => {
                        context.stdout().write_all(&data)?;
                    }
                    Err(clank_vfs::VfsError::NotFound(p)) => {
                        writeln!(context.stderr(), "cat: {p}: No such file or directory")?;
                        return Ok(ExecutionResult::new(1));
                    }
                    Err(clank_vfs::VfsError::NotAFile(p)) => {
                        writeln!(context.stderr(), "cat: {p}: Is a directory")?;
                        return Ok(ExecutionResult::new(1));
                    }
                    Err(e) => {
                        writeln!(context.stderr(), "cat: {abs_path}: {e}")?;
                        return Ok(ExecutionResult::new(1));
                    }
                }
            } else {
                // Real filesystem path
                match std::fs::read(&abs_path) {
                    Ok(data) => {
                        context.stdout().write_all(&data)?;
                    }
                    Err(e) => {
                        writeln!(context.stderr(), "cat: {abs_path}: {e}")?;
                        return Ok(ExecutionResult::new(1));
                    }
                }
            }
        }

        Ok(ExecutionResult::success())
    }
}
