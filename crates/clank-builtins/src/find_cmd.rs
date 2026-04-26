use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Find files and directories.
#[derive(Parser, Debug)]
#[command(name = "find", disable_help_flag = true)]
pub struct FindCommand {
    /// Starting directory (default: current directory).
    #[arg(default_value = ".")]
    path: String,

    /// Name pattern to match (glob syntax).
    #[arg(short = 'n', long = "name")]
    name: Option<String>,

    /// Type filter: f (file) or d (directory).
    #[arg(short = 't', long = "type")]
    file_type: Option<String>,
}

impl ManifestProvider for FindCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("find", "Search for files and directories");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Search for files in a directory hierarchy.\nFlags: -name (glob pattern), -type f|d."
                .to_string();
        m
    }
}

impl builtins::Command for FindCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let start = resolve_path(&self.path);
        let pattern = self
            .name
            .as_ref()
            .map(|n| glob::Pattern::new(n).unwrap_or_else(|_| glob::Pattern::new("*").unwrap()));

        // Try VFS first
        if let Some(vfs) = clank_vfs::try_vfs()
            && vfs.is_virtual_path(&start)
        {
            self.find_vfs(&vfs, &start, &pattern, &context)?;
            return Ok(ExecutionResult::success());
        }

        // Real filesystem
        self.find_real(&start, &pattern, &context)?;
        Ok(ExecutionResult::success())
    }
}

#[allow(clippy::result_large_err)]
impl FindCommand {
    fn matches_type(&self, is_dir: bool) -> bool {
        match self.file_type.as_deref() {
            Some("f") => !is_dir,
            Some("d") => is_dir,
            _ => true,
        }
    }

    fn find_vfs(
        &self,
        vfs: &clank_vfs::Vfs,
        path: &str,
        pattern: &Option<glob::Pattern>,
        context: &ExecutionContext<'_>,
    ) -> Result<(), ClankError> {
        // Check current path
        let name = path.rsplit('/').next().unwrap_or(path);
        let is_dir = vfs.stat(path).map(|m| m.is_dir).unwrap_or(false);

        let name_matches = pattern.as_ref().is_none_or(|p| p.matches(name));
        if name_matches && self.matches_type(is_dir) {
            writeln!(context.stdout(), "{path}")?;
        }

        // Recurse into directories
        if is_dir && let Ok(entries) = vfs.readdir(path) {
            for entry in entries {
                let child = if path == "/" {
                    format!("/{}", entry.name)
                } else {
                    format!("{}/{}", path, entry.name)
                };
                self.find_vfs(vfs, &child, pattern, context)?;
            }
        }
        Ok(())
    }

    fn find_real(
        &self,
        path: &str,
        pattern: &Option<glob::Pattern>,
        context: &ExecutionContext<'_>,
    ) -> Result<(), ClankError> {
        let p = std::path::Path::new(path);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string());
        let is_dir = p.is_dir();

        let name_matches = pattern.as_ref().is_none_or(|pat| pat.matches(&name));
        if name_matches && self.matches_type(is_dir) {
            writeln!(context.stdout(), "{path}")?;
        }

        if is_dir && let Ok(entries) = std::fs::read_dir(p) {
            let mut sorted: Vec<_> = entries.filter_map(|e| e.ok()).collect();
            sorted.sort_by_key(|e| e.file_name());
            for entry in sorted {
                let child = entry.path().to_string_lossy().to_string();
                self.find_real(&child, pattern, context)?;
            }
        }
        Ok(())
    }
}
