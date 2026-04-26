use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Report or omit repeated lines.
#[derive(Parser, Debug)]
#[command(name = "uniq", disable_help_flag = true)]
pub struct UniqCommand {
    /// Prefix lines with the number of occurrences.
    #[arg(short = 'c')]
    count: bool,

    /// Only print duplicate lines.
    #[arg(short = 'd')]
    duplicates_only: bool,

    /// File to process (reads stdin if omitted).
    file: Option<String>,
}

impl ManifestProvider for UniqCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("uniq", "Report or omit repeated lines");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Filter adjacent matching lines from input.\nFlags: -c (count), -d (duplicates only)."
                .to_string();
        m
    }
}

impl builtins::Command for UniqCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let text = match &self.file {
            Some(path) => {
                let abs = resolve_path(path);
                read_file_text_uniq(&abs, &context)?
            }
            None => {
                let mut stdin = context.stdin();
                let mut buf = Vec::new();
                use std::io::Read;
                let _ = stdin.read_to_end(&mut buf);
                String::from_utf8_lossy(&buf).to_string()
            }
        };

        let lines: Vec<&str> = text.lines().collect();
        if lines.is_empty() {
            return Ok(ExecutionResult::success());
        }

        let mut groups: Vec<(&str, usize)> = Vec::new();
        for line in &lines {
            if let Some(last) = groups.last_mut()
                && last.0 == *line
            {
                last.1 += 1;
                continue;
            }
            groups.push((line, 1));
        }

        for (line, cnt) in &groups {
            if self.duplicates_only && *cnt == 1 {
                continue;
            }
            if self.count {
                writeln!(context.stdout(), "{:>7} {line}", cnt)?;
            } else {
                writeln!(context.stdout(), "{line}")?;
            }
        }
        Ok(ExecutionResult::success())
    }
}

fn read_file_text_uniq(path: &str, context: &ExecutionContext<'_>) -> Result<String, ClankError> {
    if let Some(vfs) = clank_vfs::try_vfs()
        && vfs.is_virtual_path(path)
    {
        return match vfs.read(path) {
            Ok(data) => Ok(String::from_utf8_lossy(&data).to_string()),
            Err(e) => {
                writeln!(context.stderr(), "uniq: {path}: {e}")?;
                Ok(String::new())
            }
        };
    }
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) => {
            writeln!(context.stderr(), "uniq: {path}: {e}")?;
            Ok(String::new())
        }
    }
}
