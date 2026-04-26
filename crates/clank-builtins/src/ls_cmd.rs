use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// VFS-aware ls builtin: list directory contents.
///
/// For virtual paths, lists from the VFS. For real paths under
/// passthrough directories (/home/, /tmp/), lists from the real filesystem.
#[derive(Parser, Debug)]
#[command(name = "ls", disable_help_flag = true)]
pub struct LsCommand {
    /// Use long listing format.
    #[arg(short = 'l')]
    long: bool,

    /// Directories or files to list.
    #[arg(trailing_var_arg = true)]
    paths: Vec<String>,
}

impl ManifestProvider for LsCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("ls", "List directory contents");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "List directory contents with optional long format (-l).\nSupports VFS virtual paths and real filesystem paths.".to_string();
        m
    }
}

impl builtins::Command for LsCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let vfs = match clank_vfs::try_vfs() {
            Some(v) => v,
            None => {
                writeln!(context.stderr(), "ls: VFS not initialized")?;
                return Ok(ExecutionResult::new(1));
            }
        };

        let paths: Vec<String> = if self.paths.is_empty() {
            // Default: current working directory
            vec![resolve_path(".")]
        } else {
            self.paths.iter().map(|p| resolve_path(p)).collect()
        };

        let multiple = paths.len() > 1;

        for (i, path) in paths.iter().enumerate() {
            if multiple {
                if i > 0 {
                    writeln!(context.stdout())?;
                }
                writeln!(context.stdout(), "{path}:")?;
            }

            if vfs.is_virtual_path(path) {
                match vfs.readdir(path) {
                    Ok(mut entries) => {
                        entries.sort_by(|a, b| a.name.cmp(&b.name));
                        if self.long {
                            self.print_long_listing(&vfs, path, &entries, &context)?;
                        } else {
                            self.print_short_listing(&entries, &context)?;
                        }
                    }
                    Err(clank_vfs::VfsError::NotFound(p)) => {
                        writeln!(context.stderr(), "ls: {p}: No such file or directory")?;
                        return Ok(ExecutionResult::new(1));
                    }
                    Err(clank_vfs::VfsError::NotADirectory(p)) => {
                        // It's a file, just print its name
                        if self.long {
                            match vfs.stat(path) {
                                Ok(meta) => {
                                    let name = p.rsplit('/').next().unwrap_or(&p);
                                    writeln!(
                                        context.stdout(),
                                        "{} {} {:>6} {}",
                                        meta.permissions,
                                        meta.owner,
                                        meta.size,
                                        name,
                                    )?;
                                }
                                Err(_) => {
                                    writeln!(context.stdout(), "{p}")?;
                                }
                            }
                        } else {
                            let name = p.rsplit('/').next().unwrap_or(&p);
                            writeln!(context.stdout(), "{name}")?;
                        }
                    }
                    Err(e) => {
                        writeln!(context.stderr(), "ls: {path}: {e}")?;
                        return Ok(ExecutionResult::new(1));
                    }
                }
            } else {
                // Real filesystem listing
                self.list_real_dir(path, &context)?;
            }
        }

        Ok(ExecutionResult::success())
    }
}

#[allow(clippy::result_large_err)]
impl LsCommand {
    fn print_short_listing(
        &self,
        entries: &[clank_vfs::DirEntry],
        context: &ExecutionContext<'_>,
    ) -> Result<(), ClankError> {
        for entry in entries {
            writeln!(context.stdout(), "{}", entry.name)?;
        }
        Ok(())
    }

    fn print_long_listing(
        &self,
        vfs: &clank_vfs::Vfs,
        parent_path: &str,
        entries: &[clank_vfs::DirEntry],
        context: &ExecutionContext<'_>,
    ) -> Result<(), ClankError> {
        for entry in entries {
            let child_path = if parent_path == "/" {
                format!("/{}", entry.name)
            } else {
                format!("{}/{}", parent_path, entry.name)
            };

            match vfs.stat(&child_path) {
                Ok(meta) => {
                    writeln!(
                        context.stdout(),
                        "{} {} {:>6} {}",
                        meta.permissions,
                        meta.owner,
                        meta.size,
                        entry.name,
                    )?;
                }
                Err(_) => {
                    // Fallback: use heuristic from DirEntry
                    let perms = if entry.is_dir {
                        "dr-xr-xr-x"
                    } else {
                        "-r--r--r--"
                    };
                    writeln!(
                        context.stdout(),
                        "{} clank clank      0 {}",
                        perms,
                        entry.name,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn list_real_dir(&self, path: &str, context: &ExecutionContext<'_>) -> Result<(), ClankError> {
        match std::fs::read_dir(path) {
            Ok(entries) => {
                let mut names: Vec<String> = entries
                    .filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect();
                names.sort();
                for name in &names {
                    writeln!(context.stdout(), "{name}")?;
                }
                Ok(())
            }
            Err(e) => {
                writeln!(context.stderr(), "ls: {path}: {e}")?;
                Ok(())
            }
        }
    }
}
