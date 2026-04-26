use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Sort lines of text.
#[derive(Parser, Debug)]
#[command(name = "sort", disable_help_flag = true)]
pub struct SortCommand {
    /// Reverse the sort order.
    #[arg(short = 'r')]
    reverse: bool,

    /// Sort numerically.
    #[arg(short = 'n')]
    numeric: bool,

    /// Output only unique lines.
    #[arg(short = 'u')]
    unique: bool,

    /// File to sort (reads stdin if omitted).
    file: Option<String>,
}

impl ManifestProvider for SortCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("sort", "Sort lines of text");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Sort lines from file or stdin.\nFlags: -r (reverse), -n (numeric), -u (unique)."
                .to_string();
        m
    }
}

impl builtins::Command for SortCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let text = match &self.file {
            Some(path) => {
                let abs = resolve_path(path);
                read_file_text_sort(&abs, &context)?
            }
            None => {
                let mut stdin = context.stdin();
                let mut buf = Vec::new();
                use std::io::Read;
                let _ = stdin.read_to_end(&mut buf);
                String::from_utf8_lossy(&buf).to_string()
            }
        };

        let mut lines: Vec<&str> = text.lines().collect();

        if self.numeric {
            lines.sort_by(|a, b| {
                let na: f64 = a.trim().parse().unwrap_or(0.0);
                let nb: f64 = b.trim().parse().unwrap_or(0.0);
                na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal)
            });
        } else {
            lines.sort();
        }

        if self.reverse {
            lines.reverse();
        }

        if self.unique {
            lines.dedup();
        }

        for line in &lines {
            writeln!(context.stdout(), "{line}")?;
        }
        Ok(ExecutionResult::success())
    }
}

fn read_file_text_sort(path: &str, context: &ExecutionContext<'_>) -> Result<String, ClankError> {
    if let Some(vfs) = clank_vfs::try_vfs()
        && vfs.is_virtual_path(path)
    {
        return match vfs.read(path) {
            Ok(data) => Ok(String::from_utf8_lossy(&data).to_string()),
            Err(e) => {
                writeln!(context.stderr(), "sort: {path}: {e}")?;
                Ok(String::new())
            }
        };
    }
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) => {
            writeln!(context.stderr(), "sort: {path}: {e}")?;
            Ok(String::new())
        }
    }
}
