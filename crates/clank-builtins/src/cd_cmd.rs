use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;
use std::sync::RwLock;

use crate::clank_cmd::ClankError;

/// Global virtual CWD state.
///
/// When set to Some(path), the shell is "inside" a virtual directory.
/// ls, cat, and other builtins resolve relative paths against this.
/// When None, the real CWD is used.
static VIRTUAL_CWD: RwLock<Option<String>> = RwLock::new(None);

/// Get the current virtual CWD, if set.
pub fn virtual_cwd() -> Option<String> {
    VIRTUAL_CWD
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

/// Set the virtual CWD.
pub fn set_virtual_cwd(path: String) {
    let mut guard = VIRTUAL_CWD.write().unwrap_or_else(|p| p.into_inner());
    *guard = Some(path);
}

/// Clear the virtual CWD (return to real filesystem CWD tracking).
pub fn clear_virtual_cwd() {
    let mut guard = VIRTUAL_CWD.write().unwrap_or_else(|p| p.into_inner());
    *guard = None;
}

/// Reset virtual CWD for testing.
pub fn reset_virtual_cwd_for_testing() {
    clear_virtual_cwd();
}

/// VFS-aware cd builtin: change directory.
///
/// For virtual paths, updates the virtual CWD without calling
/// shell.set_working_dir() (which validates against real FS).
/// For real paths, clears virtual CWD and delegates to the shell.
#[derive(Parser, Debug)]
#[command(name = "cd", disable_help_flag = true)]
pub struct CdCommand {
    /// Target directory. Defaults to $HOME if omitted.
    dir: Option<String>,
}

impl ManifestProvider for CdCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("cd", "Change the current directory");
        m.execution_scope = ExecutionScope::ParentShell;
        m.help_text = "Change the working directory. Supports VFS virtual paths,\n~ expansion, and cd - for previous directory.".to_string();
        m
    }
}

impl builtins::Command for CdCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let vfs = match clank_vfs::try_vfs() {
            Some(v) => v,
            None => {
                writeln!(context.stderr(), "cd: VFS not initialized")?;
                return Ok(ExecutionResult::new(1));
            }
        };

        let target = match &self.dir {
            Some(d) => {
                if d == "~" || d.starts_with("~/") {
                    // Expand ~ to home directory
                    let home = std::env::var("HOME").unwrap_or_else(|_| "/home".to_string());
                    if d == "~" {
                        home
                    } else {
                        format!("{}{}", home, &d[1..])
                    }
                } else if d == "-" {
                    // cd - : go to previous directory (use OLDPWD)
                    std::env::var("OLDPWD").unwrap_or_else(|_| "/".to_string())
                } else {
                    d.clone()
                }
            }
            None => {
                // No argument: go to $HOME
                std::env::var("HOME").unwrap_or_else(|_| "/home".to_string())
            }
        };

        // Resolve to absolute path
        let abs_target = resolve_cd_path(&target);

        if vfs.is_virtual_path(&abs_target) {
            // Verify the path exists and is a directory
            match vfs.stat(&abs_target) {
                Ok(meta) if meta.is_dir => {
                    // Save old CWD to OLDPWD
                    if let Some(old) = virtual_cwd() {
                        // SAFETY: clank is single-threaded at the shell command level.
                        unsafe { std::env::set_var("OLDPWD", &old) };
                    }
                    set_virtual_cwd(abs_target.clone());
                    // Update PWD env var to reflect virtual path
                    // SAFETY: clank is single-threaded at the shell command level.
                    unsafe { std::env::set_var("PWD", &abs_target) };
                    Ok(ExecutionResult::success())
                }
                Ok(_) => {
                    writeln!(context.stderr(), "cd: {abs_target}: Not a directory")?;
                    Ok(ExecutionResult::new(1))
                }
                Err(clank_vfs::VfsError::NotFound(_)) => {
                    // Virtual path not found in VFS -- fall back to real filesystem.
                    // This handles cases like `cd ~` where $HOME is /home/chinu but
                    // the VFS /home/ passthrough maps to the real home dir itself,
                    // so /home/chinu doesn't resolve inside VFS.
                    let real_path = std::path::Path::new(&abs_target);
                    if real_path.is_dir() {
                        if let Some(old) = virtual_cwd() {
                            unsafe { std::env::set_var("OLDPWD", &old) };
                        }
                        clear_virtual_cwd();
                        unsafe { std::env::set_var("PWD", &abs_target) };
                        Ok(ExecutionResult::success())
                    } else {
                        writeln!(
                            context.stderr(),
                            "cd: {abs_target}: No such file or directory"
                        )?;
                        Ok(ExecutionResult::new(1))
                    }
                }
                Err(e) => {
                    writeln!(context.stderr(), "cd: {abs_target}: {e}")?;
                    Ok(ExecutionResult::new(1))
                }
            }
        } else {
            // Real filesystem path -- clear virtual CWD
            if let Some(old) = virtual_cwd() {
                // SAFETY: clank is single-threaded at the shell command level.
                unsafe { std::env::set_var("OLDPWD", &old) };
            }
            clear_virtual_cwd();

            // Try to change to real directory
            let real_path = std::path::Path::new(&abs_target);
            if real_path.is_dir() {
                // SAFETY: clank is single-threaded at the shell command level.
                unsafe { std::env::set_var("PWD", &abs_target) };
                Ok(ExecutionResult::success())
            } else if real_path.exists() {
                writeln!(context.stderr(), "cd: {abs_target}: Not a directory")?;
                Ok(ExecutionResult::new(1))
            } else {
                writeln!(
                    context.stderr(),
                    "cd: {abs_target}: No such file or directory"
                )?;
                Ok(ExecutionResult::new(1))
            }
        }
    }
}

/// VFS-aware pwd builtin: print working directory.
///
/// Returns virtual CWD if set, otherwise the shell's real working directory.
#[derive(Parser, Debug)]
#[command(name = "pwd", disable_help_flag = true)]
pub struct PwdCommand {}

impl ManifestProvider for PwdCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("pwd", "Print the current working directory");
        m.execution_scope = ExecutionScope::ParentShell;
        m.help_text = "Print the current working directory path.\nReturns virtual CWD if inside a VFS directory.".to_string();
        m
    }
}

impl builtins::Command for PwdCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let cwd = if let Some(vcwd) = virtual_cwd() {
            vcwd
        } else {
            std::env::var("PWD").unwrap_or_else(|_| {
                std::env::current_dir()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|_| "/".to_string())
            })
        };
        writeln!(context.stdout(), "{cwd}")?;
        Ok(ExecutionResult::success())
    }
}

/// Resolve a cd target path to an absolute path.
///
/// Handles `.` and `..` components, resolving against virtual CWD if set.
fn resolve_cd_path(target: &str) -> String {
    if target.starts_with('/') {
        normalize_abs_path(target)
    } else {
        // Relative path: resolve against virtual CWD or real CWD
        let base = if let Some(vcwd) = virtual_cwd() {
            vcwd
        } else {
            std::env::var("PWD").unwrap_or_else(|_| {
                std::env::current_dir()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|_| "/".to_string())
            })
        };
        let combined = format!("{base}/{target}");
        normalize_abs_path(&combined)
    }
}

/// Normalize an absolute path: resolve `.` and `..` components.
fn normalize_abs_path(path: &str) -> String {
    let mut components: Vec<&str> = Vec::new();
    for part in path.split('/').filter(|c| !c.is_empty()) {
        match part {
            "." => {}
            ".." => {
                components.pop();
            }
            _ => {
                components.push(part);
            }
        }
    }
    if components.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", components.join("/"))
    }
}
