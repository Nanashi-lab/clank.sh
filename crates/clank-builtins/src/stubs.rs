use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_auth::AuthorizationPolicy;
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

/// Generate a stub command struct that prints a message and exits 127.
macro_rules! stub_command {
    ($name:ident, $cmd_name:expr, $message:expr, $manifest_fn:expr) => {
        #[derive(Parser, Debug)]
        #[command(name = $cmd_name, disable_help_flag = true)]
        pub struct $name {
            #[arg(trailing_var_arg = true)]
            _args: Vec<String>,
        }

        impl ManifestProvider for $name {
            fn manifest() -> CommandManifest {
                $manifest_fn()
            }
        }

        impl builtins::Command for $name {
            type Error = ClankError;

            async fn execute(
                &self,
                context: ExecutionContext<'_>,
            ) -> Result<ExecutionResult, Self::Error> {
                writeln!(context.stderr(), "{}", $message)?;
                Ok(ExecutionResult::new(127))
            }
        }
    };
}

// Tier 2: stub-with-manifest (not yet implemented)
stub_command!(SedCommand, "sed", "sed: not yet implemented", || {
    let mut m =
        CommandManifest::builder("sed", "Stream editor for filtering and transforming text");
    m.execution_scope = ExecutionScope::ShellInternal;
    m.help_text = "Not yet implemented. Will support basic stream editing.".to_string();
    m
});

stub_command!(AwkCommand, "awk", "awk: not yet implemented", || {
    let mut m = CommandManifest::builder("awk", "Pattern scanning and processing language");
    m.execution_scope = ExecutionScope::ShellInternal;
    m.help_text = "Not yet implemented. Will support basic text processing.".to_string();
    m
});

stub_command!(XargsCommand, "xargs", "xargs: not yet implemented", || {
    let mut m = CommandManifest::builder("xargs", "Build and execute command lines from stdin");
    m.execution_scope = ExecutionScope::ShellInternal;
    m.help_text = "Not yet implemented. Will support building commands from input.".to_string();
    m
});

stub_command!(DiffCommand, "diff", "diff: not yet implemented", || {
    let mut m = CommandManifest::builder("diff", "Compare files line by line");
    m.execution_scope = ExecutionScope::ShellInternal;
    m.help_text = "Not yet implemented. Will support unified diff output.".to_string();
    m
});

stub_command!(PatchCommand, "patch", "patch: not yet implemented", || {
    let mut m = CommandManifest::builder("patch", "Apply a diff file to an original");
    m.execution_scope = ExecutionScope::ShellInternal;
    m.help_text = "Not yet implemented. Will support applying unified diffs.".to_string();
    m
});

stub_command!(TrCommand, "tr", "tr: not yet implemented", || {
    let mut m = CommandManifest::builder("tr", "Translate or delete characters");
    m.execution_scope = ExecutionScope::ShellInternal;
    m.help_text = "Not yet implemented. Will support character translation.".to_string();
    m
});

stub_command!(CutCommand, "cut", "cut: not yet implemented", || {
    let mut m = CommandManifest::builder("cut", "Remove sections from each line of files");
    m.execution_scope = ExecutionScope::ShellInternal;
    m.help_text = "Not yet implemented. Will support field and character extraction.".to_string();
    m
});

// Tier 3: stub-with-clear-error (requires future phase)
stub_command!(
    CurlCommand,
    "curl",
    "curl: requires Phase 7 (HTTP client)",
    || {
        let mut m = CommandManifest::builder("curl", "Transfer data from or to a server");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.authorization_policy = AuthorizationPolicy::Confirm;
        m.help_text =
            "Requires Phase 7 (HTTP client). Will support HTTP GET/POST requests.".to_string();
        m
    }
);

stub_command!(
    WgetCommand,
    "wget",
    "wget: requires Phase 7 (HTTP client)",
    || {
        let mut m = CommandManifest::builder("wget", "Non-interactive network downloader");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.authorization_policy = AuthorizationPolicy::Confirm;
        m.help_text = "Requires Phase 7 (HTTP client). Will support file downloads.".to_string();
        m
    }
);

stub_command!(
    JqCommand,
    "jq",
    "jq: requires Phase 7 (JSON processing)",
    || {
        let mut m = CommandManifest::builder("jq", "Command-line JSON processor");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.authorization_policy = AuthorizationPolicy::Confirm;
        m.help_text = "Requires Phase 7 (JSON processing). Will support JSON querying.".to_string();
        m
    }
);

stub_command!(
    FgCommand,
    "fg",
    "fg: requires Phase 9 (job control)",
    || {
        let mut m = CommandManifest::builder("fg", "Move job to foreground");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Requires Phase 9 (job control).".to_string();
        m
    }
);

stub_command!(
    BgCommand,
    "bg",
    "bg: requires Phase 9 (job control)",
    || {
        let mut m = CommandManifest::builder("bg", "Move job to background");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Requires Phase 9 (job control).".to_string();
        m
    }
);

stub_command!(
    JobsCommand,
    "jobs",
    "jobs: requires Phase 9 (job control)",
    || {
        let mut m = CommandManifest::builder("jobs", "List active jobs");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Requires Phase 9 (job control).".to_string();
        m
    }
);

stub_command!(
    WaitCommand,
    "wait",
    "wait: requires Phase 9 (job control)",
    || {
        let mut m = CommandManifest::builder("wait", "Wait for job completion");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Requires Phase 9 (job control).".to_string();
        m
    }
);

stub_command!(
    HistoryCommand,
    "history",
    "history: requires Phase 9 (interactive layer)",
    || {
        let mut m = CommandManifest::builder("history", "Display command history");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Requires Phase 9 (interactive layer).".to_string();
        m
    }
);
