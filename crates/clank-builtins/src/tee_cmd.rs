use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;
use crate::vfs_helpers::resolve_path;

/// Read from stdin and write to stdout and files.
#[derive(Parser, Debug)]
#[command(name = "tee", disable_help_flag = true)]
pub struct TeeCommand {
    /// Append to files instead of overwriting.
    #[arg(short = 'a')]
    append: bool,

    /// Files to write to.
    #[arg(trailing_var_arg = true)]
    files: Vec<String>,
}

impl ManifestProvider for TeeCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("tee", "Read stdin and write to stdout and files");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Copy stdin to stdout and each FILE.\nUse -a to append instead of overwrite."
            .to_string();
        m
    }
}

impl builtins::Command for TeeCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let mut stdin = context.stdin();
        let mut buf = Vec::new();
        use std::io::Read;
        let _ = stdin.read_to_end(&mut buf);

        // Write to stdout
        context.stdout().write_all(&buf)?;

        // Write to each file
        for file in &self.files {
            let abs = resolve_path(file);

            if let Some(vfs) = clank_vfs::try_vfs()
                && vfs.is_virtual_path(&abs)
            {
                // Try VFS write
                if let Err(e) = vfs.write(&abs, &buf) {
                    writeln!(context.stderr(), "tee: {abs}: {e}")?;
                }
                continue;
            }

            let result = if self.append {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&abs)
            } else {
                std::fs::File::create(&abs)
            };
            match result {
                Ok(mut f) => {
                    if let Err(e) = f.write_all(&buf) {
                        writeln!(context.stderr(), "tee: {abs}: {e}")?;
                    }
                }
                Err(e) => {
                    writeln!(context.stderr(), "tee: {abs}: {e}")?;
                }
            }
        }
        Ok(ExecutionResult::success())
    }
}
