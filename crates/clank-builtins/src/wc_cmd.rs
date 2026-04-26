use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Count lines, words, and bytes.
#[derive(Parser, Debug)]
#[command(name = "wc", disable_help_flag = true)]
pub struct WcCommand {
    /// Print line count only.
    #[arg(short = 'l')]
    lines: bool,

    /// Print word count only.
    #[arg(short = 'w')]
    words: bool,

    /// Print byte count only.
    #[arg(short = 'c')]
    bytes: bool,

    /// Files to count (reads stdin if omitted).
    #[arg(trailing_var_arg = true)]
    files: Vec<String>,
}

impl ManifestProvider for WcCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("wc", "Count lines, words, and bytes");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Print line, word, and byte counts for files or stdin.\nFlags: -l (lines), -w (words), -c (bytes).".to_string();
        m
    }
}

impl builtins::Command for WcCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let show_all = !self.lines && !self.words && !self.bytes;

        if self.files.is_empty() {
            let mut stdin = context.stdin();
            let mut buf = Vec::new();
            use std::io::Read;
            let _ = stdin.read_to_end(&mut buf);
            let text = String::from_utf8_lossy(&buf);
            self.print_counts(&text, buf.len(), None, show_all, &context)?;
        } else {
            for file in &self.files {
                let abs = resolve_path(file);
                let data = read_file_bytes(&abs, &context)?;
                let text = String::from_utf8_lossy(&data);
                let show_name = self.files.len() > 1;
                self.print_counts(
                    &text,
                    data.len(),
                    if show_name { Some(&abs) } else { None },
                    show_all,
                    &context,
                )?;
            }
        }
        Ok(ExecutionResult::success())
    }
}

#[allow(clippy::result_large_err)]
impl WcCommand {
    fn print_counts(
        &self,
        text: &str,
        byte_count: usize,
        name: Option<&str>,
        show_all: bool,
        context: &ExecutionContext<'_>,
    ) -> Result<(), ClankError> {
        let line_count = text.lines().count();
        let word_count = text.split_whitespace().count();

        let mut parts = Vec::new();
        if show_all || self.lines {
            parts.push(format!("{:>8}", line_count));
        }
        if show_all || self.words {
            parts.push(format!("{:>8}", word_count));
        }
        if show_all || self.bytes {
            parts.push(format!("{:>8}", byte_count));
        }
        let mut line = parts.join("");
        if let Some(n) = name {
            line.push(' ');
            line.push_str(n);
        }
        writeln!(context.stdout(), "{line}")?;
        Ok(())
    }
}

fn read_file_bytes(path: &str, context: &ExecutionContext<'_>) -> Result<Vec<u8>, ClankError> {
    if let Some(vfs) = clank_vfs::try_vfs()
        && vfs.is_virtual_path(path)
    {
        return match vfs.read(path) {
            Ok(data) => Ok(data),
            Err(e) => {
                writeln!(context.stderr(), "wc: {path}: {e}")?;
                Ok(Vec::new())
            }
        };
    }
    match std::fs::read(path) {
        Ok(d) => Ok(d),
        Err(e) => {
            writeln!(context.stderr(), "wc: {path}: {e}")?;
            Ok(Vec::new())
        }
    }
}
