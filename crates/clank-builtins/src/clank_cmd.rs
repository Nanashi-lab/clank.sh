use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

/// Error type for clank builtins.
#[derive(Debug, thiserror::Error)]
pub enum ClankError {
    #[error(transparent)]
    Shell(#[from] brush_core::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl brush_core::BuiltinError for ClankError {}

impl From<&ClankError> for brush_core::ExecutionExitCode {
    fn from(value: &ClankError) -> Self {
        match value {
            ClankError::Shell(e) => e.into(),
            ClankError::Io(_) => Self::GeneralError,
        }
    }
}

/// The clank meta-command namespace.
#[derive(Parser, Debug)]
#[command(name = "clank", disable_help_flag = true)]
pub struct ClankCommand {
    #[command(subcommand)]
    pub subcommand: ClankSubcommand,
}

/// Subcommands for the clank builtin.
#[derive(Parser, Debug)]
pub enum ClankSubcommand {
    /// Print clank shell information.
    Info,
}

impl ManifestProvider for ClankCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("clank", "Clank shell meta-command");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Clank shell management commands.".to_string();
        m = m.with_subcommand(CommandManifest::builder(
            "info",
            "Print clank shell information",
        ));
        m
    }
}

impl builtins::Command for ClankCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        match &self.subcommand {
            ClankSubcommand::Info => {
                writeln!(context.stdout(), "clank {}", env!("CARGO_PKG_VERSION"))?;
                writeln!(context.stdout(), "brush-core: 0.4.0")?;

                #[cfg(target_family = "wasm")]
                writeln!(context.stdout(), "target: wasm32-wasip2")?;
                #[cfg(not(target_family = "wasm"))]
                writeln!(context.stdout(), "target: native")?;

                if cfg!(feature = "interactive") {
                    writeln!(context.stdout(), "features: interactive")?;
                } else {
                    writeln!(context.stdout(), "features: (none)")?;
                }

                Ok(ExecutionResult::success())
            }
        }
    }
}
