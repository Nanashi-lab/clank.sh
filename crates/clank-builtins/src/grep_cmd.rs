use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use regex::Regex;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// VFS-aware grep builtin: search for patterns in files.
#[derive(Parser, Debug)]
#[command(name = "grep", disable_help_flag = true)]
pub struct GrepCommand {
    /// Case-insensitive matching.
    #[arg(short = 'i')]
    ignore_case: bool,

    /// Recursive search.
    #[arg(short = 'r')]
    recursive: bool,

    /// Show line numbers.
    #[arg(short = 'n')]
    line_numbers: bool,

    /// Only print a count of matching lines.
    #[arg(short = 'c')]
    count: bool,

    /// Only print filenames containing matches.
    #[arg(short = 'l')]
    files_with_matches: bool,

    /// Pattern to search for.
    pattern: String,

    /// Files or directories to search.
    #[arg(trailing_var_arg = true)]
    paths: Vec<String>,
}

impl ManifestProvider for GrepCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("grep", "Search for patterns in files");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Search for PATTERN in each FILE or stdin.\nFlags: -i (case-insensitive), -r (recursive), -n (line numbers), -c (count), -l (files only).".to_string();
        m
    }
}

impl builtins::Command for GrepCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let pattern_str = if self.ignore_case {
            format!("(?i){}", self.pattern)
        } else {
            self.pattern.clone()
        };
        let re = match Regex::new(&pattern_str) {
            Ok(r) => r,
            Err(e) => {
                writeln!(context.stderr(), "grep: invalid pattern: {e}")?;
                return Ok(ExecutionResult::new(2));
            }
        };

        let mut found_any = false;

        if self.paths.is_empty() {
            // Read from stdin
            let mut stdin = context.stdin();
            let mut buf = Vec::new();
            use std::io::Read;
            let _ = stdin.read_to_end(&mut buf);
            let text = String::from_utf8_lossy(&buf);
            let mut count = 0u64;
            for (i, line) in text.lines().enumerate() {
                if re.is_match(line) {
                    found_any = true;
                    count += 1;
                    if !self.count && !self.files_with_matches {
                        if self.line_numbers {
                            writeln!(context.stdout(), "{}:{}", i + 1, line)?;
                        } else {
                            writeln!(context.stdout(), "{}", line)?;
                        }
                    }
                }
            }
            if self.count {
                writeln!(context.stdout(), "{count}")?;
            }
        } else {
            let show_filename = self.paths.len() > 1 || self.recursive;
            for path_arg in &self.paths {
                let abs = resolve_path(path_arg);
                self.grep_path(&re, &abs, show_filename, &mut found_any, &context)?;
            }
        }

        if found_any {
            Ok(ExecutionResult::success())
        } else {
            Ok(ExecutionResult::new(1))
        }
    }
}

#[allow(clippy::result_large_err)]
impl GrepCommand {
    fn grep_path(
        &self,
        re: &Regex,
        path: &str,
        show_filename: bool,
        found_any: &mut bool,
        context: &ExecutionContext<'_>,
    ) -> Result<(), ClankError> {
        let vfs = clank_vfs::try_vfs();

        // Check if path is a directory
        let is_dir = if let Some(ref v) = vfs {
            if v.is_virtual_path(path) {
                v.stat(path).map(|m| m.is_dir).unwrap_or(false)
            } else {
                std::path::Path::new(path).is_dir()
            }
        } else {
            std::path::Path::new(path).is_dir()
        };

        if is_dir {
            if !self.recursive {
                writeln!(context.stderr(), "grep: {path}: Is a directory")?;
                return Ok(());
            }
            // Recursive: list dir and recurse
            if let Some(ref v) = vfs
                && v.is_virtual_path(path)
            {
                if let Ok(entries) = v.readdir(path) {
                    for entry in entries {
                        let child = if path == "/" {
                            format!("/{}", entry.name)
                        } else {
                            format!("{}/{}", path, entry.name)
                        };
                        self.grep_path(re, &child, true, found_any, context)?;
                    }
                }
                return Ok(());
            }
            // Real FS directory
            if let Ok(entries) = std::fs::read_dir(path) {
                let mut names: Vec<_> = entries.filter_map(|e| e.ok()).collect();
                names.sort_by_key(|e| e.file_name());
                for entry in names {
                    let child = entry.path().to_string_lossy().to_string();
                    self.grep_path(re, &child, true, found_any, context)?;
                }
            }
            return Ok(());
        }

        // Read file contents
        let data = if let Some(ref v) = vfs {
            if v.is_virtual_path(path) {
                match v.read(path) {
                    Ok(d) => d,
                    Err(e) => {
                        writeln!(context.stderr(), "grep: {path}: {e}")?;
                        return Ok(());
                    }
                }
            } else {
                match std::fs::read(path) {
                    Ok(d) => d,
                    Err(e) => {
                        writeln!(context.stderr(), "grep: {path}: {e}")?;
                        return Ok(());
                    }
                }
            }
        } else {
            match std::fs::read(path) {
                Ok(d) => d,
                Err(e) => {
                    writeln!(context.stderr(), "grep: {path}: {e}")?;
                    return Ok(());
                }
            }
        };

        let text = String::from_utf8_lossy(&data);
        let mut count = 0u64;
        for (i, line) in text.lines().enumerate() {
            if re.is_match(line) {
                *found_any = true;
                count += 1;
                if self.files_with_matches {
                    writeln!(context.stdout(), "{path}")?;
                    return Ok(());
                }
                if !self.count {
                    if show_filename && self.line_numbers {
                        writeln!(context.stdout(), "{path}:{}:{}", i + 1, line)?;
                    } else if show_filename {
                        writeln!(context.stdout(), "{path}:{}", line)?;
                    } else if self.line_numbers {
                        writeln!(context.stdout(), "{}:{}", i + 1, line)?;
                    } else {
                        writeln!(context.stdout(), "{}", line)?;
                    }
                }
            }
        }
        if self.count {
            if show_filename {
                writeln!(context.stdout(), "{path}:{count}")?;
            } else {
                writeln!(context.stdout(), "{count}")?;
            }
        }
        Ok(())
    }
}
