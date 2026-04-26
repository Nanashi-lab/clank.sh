use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Display the last lines of a file or stdin.
#[derive(Parser, Debug)]
#[command(name = "tail", disable_help_flag = true)]
pub struct TailCommand {
    /// Number of lines to display (default 10).
    #[arg(short = 'n', default_value = "10")]
    lines: usize,

    /// File to read (reads stdin if omitted).
    file: Option<String>,
}

impl ManifestProvider for TailCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("tail", "Display the last lines of a file");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Output the last N lines of a file or stdin (default 10).".to_string();
        m
    }
}

impl builtins::Command for TailCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let text = match &self.file {
            Some(path) => {
                let abs = resolve_path(path);
                read_file_text_tail(&abs, &context)?
            }
            None => {
                let mut stdin = context.stdin();
                let mut buf = Vec::new();
                use std::io::Read;
                let _ = stdin.read_to_end(&mut buf);
                String::from_utf8_lossy(&buf).to_string()
            }
        };

        let all_lines: Vec<&str> = text.lines().collect();
        let start = all_lines.len().saturating_sub(self.lines);
        for line in &all_lines[start..] {
            writeln!(context.stdout(), "{}", line)?;
        }
        Ok(ExecutionResult::success())
    }
}

fn read_file_text_tail(path: &str, context: &ExecutionContext<'_>) -> Result<String, ClankError> {
    if let Some(vfs) = clank_vfs::try_vfs()
        && vfs.is_virtual_path(path)
    {
        return match vfs.read(path) {
            Ok(data) => Ok(String::from_utf8_lossy(&data).to_string()),
            Err(e) => {
                writeln!(context.stderr(), "tail: {path}: {e}")?;
                Ok(String::new())
            }
        };
    }
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) => {
            writeln!(context.stderr(), "tail: {path}: {e}")?;
            Ok(String::new())
        }
    }
}
