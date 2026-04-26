#![allow(clippy::result_large_err)]

pub mod ask_cmd;
pub mod cat_cmd;
pub mod cd_cmd;
pub mod clank_cmd;
pub mod context_cmd;
pub mod cp_cmd;
pub mod env_cmd;
pub mod export_cmd;
pub mod fg_cmd;
pub mod file_cmd;
pub mod find_cmd;
pub mod grease_cmd;
pub mod grep_cmd;
pub mod head_cmd;
pub mod history_cmd;
pub mod jobs_cmd;
pub mod kill_cmd;
pub mod ls_cmd;
pub mod mkdir_cmd;
pub mod mv_cmd;
pub mod prompt_user_cmd;
pub mod ps_cmd;
pub mod rm_cmd;
pub mod sleep_cmd;
pub mod sort_cmd;
pub mod stat_cmd;
pub mod tail_cmd;
pub mod tee_cmd;
pub mod touch_cmd;
pub mod uniq_cmd;
pub mod unset_cmd;
pub mod vfs_helpers;
pub mod wait_cmd;
pub mod wc_cmd;
// Resolution builtins
pub mod man_cmd;
pub mod type_cmd;
pub mod which_cmd;
// AI model management
pub mod bg_cmd;
pub mod model_cmd;
// Stub commands (tier 2 + tier 3)
pub mod stubs;

pub use clank_cmd::{ClankCommand, ClankSubcommand};

use std::collections::HashMap;

use brush_core::{ShellBuilder, ShellBuilderState, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};

/// Return all clank-specific builtin registrations as a HashMap.
///
/// Used by both `register_builtins()` (builder path) and `create_options()`
/// (interactive path) to keep builtin sets in sync.
pub fn builtin_registrations() -> HashMap<String, builtins::Registration> {
    let mut m = HashMap::new();
    m.insert("clank".into(), builtins::builtin::<ClankCommand>());
    m.insert("ps".into(), builtins::builtin::<ps_cmd::PsCommand>());
    m.insert("cat".into(), builtins::builtin::<cat_cmd::CatCommand>());
    m.insert("ls".into(), builtins::builtin::<ls_cmd::LsCommand>());
    m.insert("cd".into(), builtins::builtin::<cd_cmd::CdCommand>());
    m.insert("pwd".into(), builtins::builtin::<cd_cmd::PwdCommand>());
    m.insert(
        "context".into(),
        builtins::builtin::<context_cmd::ContextCommand>(),
    );
    m.insert(
        "export".into(),
        builtins::builtin::<export_cmd::ExportCommand>(),
    );
    m.insert(
        "unset".into(),
        builtins::builtin::<unset_cmd::UnsetCommand>(),
    );
    // Tier 1: fully-implemented utilities
    m.insert("grep".into(), builtins::builtin::<grep_cmd::GrepCommand>());
    m.insert("head".into(), builtins::builtin::<head_cmd::HeadCommand>());
    m.insert("tail".into(), builtins::builtin::<tail_cmd::TailCommand>());
    m.insert("cp".into(), builtins::builtin::<cp_cmd::CpCommand>());
    m.insert("mv".into(), builtins::builtin::<mv_cmd::MvCommand>());
    m.insert("rm".into(), builtins::builtin::<rm_cmd::RmCommand>());
    m.insert(
        "mkdir".into(),
        builtins::builtin::<mkdir_cmd::MkdirCommand>(),
    );
    m.insert(
        "touch".into(),
        builtins::builtin::<touch_cmd::TouchCommand>(),
    );
    m.insert("find".into(), builtins::builtin::<find_cmd::FindCommand>());
    m.insert("wc".into(), builtins::builtin::<wc_cmd::WcCommand>());
    m.insert("sort".into(), builtins::builtin::<sort_cmd::SortCommand>());
    m.insert("uniq".into(), builtins::builtin::<uniq_cmd::UniqCommand>());
    m.insert("tee".into(), builtins::builtin::<tee_cmd::TeeCommand>());
    m.insert("env".into(), builtins::builtin::<env_cmd::EnvCommand>());
    m.insert("kill".into(), builtins::builtin::<kill_cmd::KillCommand>());
    m.insert("stat".into(), builtins::builtin::<stat_cmd::StatCommand>());
    m.insert("file".into(), builtins::builtin::<file_cmd::FileCommand>());
    m.insert(
        "sleep".into(),
        builtins::builtin::<sleep_cmd::SleepCommand>(),
    );
    // Resolution builtins
    m.insert("type".into(), builtins::builtin::<type_cmd::TypeCommand>());
    m.insert(
        "which".into(),
        builtins::builtin::<which_cmd::WhichCommand>(),
    );
    m.insert("man".into(), builtins::builtin::<man_cmd::ManCommand>());
    m.insert(
        "grease".into(),
        builtins::builtin::<grease_cmd::GreaseCommand>(),
    );
    // AI commands
    m.insert("ask".into(), builtins::builtin::<ask_cmd::AskCommand>());
    m.insert(
        "model".into(),
        builtins::builtin::<model_cmd::ModelCommand>(),
    );
    // Tier 2 stubs (not yet implemented)
    m.insert("sed".into(), builtins::builtin::<stubs::SedCommand>());
    m.insert("awk".into(), builtins::builtin::<stubs::AwkCommand>());
    m.insert("xargs".into(), builtins::builtin::<stubs::XargsCommand>());
    m.insert("diff".into(), builtins::builtin::<stubs::DiffCommand>());
    m.insert("patch".into(), builtins::builtin::<stubs::PatchCommand>());
    m.insert("tr".into(), builtins::builtin::<stubs::TrCommand>());
    m.insert("cut".into(), builtins::builtin::<stubs::CutCommand>());
    // Tier 3 stubs (requires future phase)
    m.insert("curl".into(), builtins::builtin::<stubs::CurlCommand>());
    m.insert("wget".into(), builtins::builtin::<stubs::WgetCommand>());
    m.insert("jq".into(), builtins::builtin::<stubs::JqCommand>());
    m.insert(
        "prompt-user".into(),
        builtins::builtin::<prompt_user_cmd::PromptUserCommand>(),
    );
    m.insert("fg".into(), builtins::builtin::<fg_cmd::FgCommand>());
    m.insert("bg".into(), builtins::builtin::<bg_cmd::BgCommand>());
    m.insert("jobs".into(), builtins::builtin::<jobs_cmd::JobsCommand>());
    m.insert("wait".into(), builtins::builtin::<wait_cmd::WaitCommand>());
    m.insert(
        "history".into(),
        builtins::builtin::<history_cmd::HistoryCommand>(),
    );
    m
}

/// Register all clank-specific builtins onto a shell builder.
pub fn register_builtins<S: ShellBuilderState>(builder: ShellBuilder<S>) -> ShellBuilder<S> {
    builder.builtins(builtin_registrations())
}

/// Register manifests for all builtins in the global ManifestRegistry.
///
/// Call this during shell init after `init_manifest_registry()`.
/// Registers manifests for:
/// - All clank-owned builtins (with ManifestProvider implementations)
/// - All brush-core builtins we don't own (simple manifests)
pub fn register_manifests() {
    let reg = clank_manifest::manifest_registry();
    let mut guard = reg.write().unwrap_or_else(|p| p.into_inner());

    // Clank-owned builtins
    guard.register(ClankCommand::manifest());
    guard.register(ps_cmd::PsCommand::manifest());
    guard.register(cat_cmd::CatCommand::manifest());
    guard.register(ls_cmd::LsCommand::manifest());
    guard.register(cd_cmd::CdCommand::manifest());
    guard.register(cd_cmd::PwdCommand::manifest());
    guard.register(context_cmd::ContextCommand::manifest());
    guard.register(export_cmd::ExportCommand::manifest());
    guard.register(unset_cmd::UnsetCommand::manifest());
    guard.register(grep_cmd::GrepCommand::manifest());
    guard.register(head_cmd::HeadCommand::manifest());
    guard.register(tail_cmd::TailCommand::manifest());
    guard.register(cp_cmd::CpCommand::manifest());
    guard.register(mv_cmd::MvCommand::manifest());
    guard.register(rm_cmd::RmCommand::manifest());
    guard.register(mkdir_cmd::MkdirCommand::manifest());
    guard.register(touch_cmd::TouchCommand::manifest());
    guard.register(find_cmd::FindCommand::manifest());
    guard.register(wc_cmd::WcCommand::manifest());
    guard.register(sort_cmd::SortCommand::manifest());
    guard.register(uniq_cmd::UniqCommand::manifest());
    guard.register(tee_cmd::TeeCommand::manifest());
    guard.register(env_cmd::EnvCommand::manifest());
    guard.register(kill_cmd::KillCommand::manifest());
    guard.register(stat_cmd::StatCommand::manifest());
    guard.register(file_cmd::FileCommand::manifest());
    guard.register(sleep_cmd::SleepCommand::manifest());
    // Resolution builtins
    guard.register(type_cmd::TypeCommand::manifest());
    guard.register(which_cmd::WhichCommand::manifest());
    guard.register(man_cmd::ManCommand::manifest());
    guard.register(grease_cmd::GreaseCommand::manifest());
    // AI commands
    guard.register(ask_cmd::AskCommand::manifest());
    guard.register(model_cmd::ModelCommand::manifest());
    // Tier 2 stubs
    guard.register(stubs::SedCommand::manifest());
    guard.register(stubs::AwkCommand::manifest());
    guard.register(stubs::XargsCommand::manifest());
    guard.register(stubs::DiffCommand::manifest());
    guard.register(stubs::PatchCommand::manifest());
    guard.register(stubs::TrCommand::manifest());
    guard.register(stubs::CutCommand::manifest());
    // Tier 3 stubs
    guard.register(stubs::CurlCommand::manifest());
    guard.register(stubs::WgetCommand::manifest());
    guard.register(stubs::JqCommand::manifest());
    guard.register(prompt_user_cmd::PromptUserCommand::manifest());
    guard.register(fg_cmd::FgCommand::manifest());
    guard.register(bg_cmd::BgCommand::manifest());
    guard.register(jobs_cmd::JobsCommand::manifest());
    guard.register(wait_cmd::WaitCommand::manifest());
    guard.register(history_cmd::HistoryCommand::manifest());

    // Brush-core builtins we don't own -- simple manifests
    // Authorization policy matches PolicyEngine heuristics so manifest-first resolution is correct.
    use clank_auth::AuthorizationPolicy as AP;
    let brush_builtins: &[(&str, &str, ExecutionScope, AP)] = &[
        (
            "echo",
            "Display a line of text",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "true",
            "Return a successful exit status",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "false",
            "Return an unsuccessful exit status",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "test",
            "Evaluate conditional expression",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "[",
            "Evaluate conditional expression",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "printf",
            "Format and print data",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "read",
            "Read a line from stdin",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "alias",
            "Define or display aliases",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "source",
            "Execute commands from a file",
            ExecutionScope::ParentShell,
            AP::SudoOnly,
        ),
        (
            "exec",
            "Replace the shell with a command",
            ExecutionScope::ParentShell,
            AP::SudoOnly,
        ),
        (
            "exit",
            "Exit the shell",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "set",
            "Set or unset shell options",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "shift",
            "Shift positional parameters",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "trap",
            "Set signal handlers",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "return",
            "Return from a function",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "break",
            "Exit from a loop",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "continue",
            "Continue to next loop iteration",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "eval",
            "Evaluate arguments as a command",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "command",
            "Execute a command bypassing functions",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "builtin",
            "Execute a shell builtin",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "declare",
            "Declare variables and attributes",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "local",
            "Define local variables",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "readonly",
            "Mark variables as read-only",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
        (
            "let",
            "Evaluate arithmetic expressions",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "getopts",
            "Parse positional parameters",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "hash",
            "Remember command locations",
            ExecutionScope::ShellInternal,
            AP::Allow,
        ),
        (
            "umask",
            "Set file creation mask",
            ExecutionScope::ParentShell,
            AP::Allow,
        ),
    ];

    for &(name, synopsis, ref scope, ref policy) in brush_builtins {
        let mut m = CommandManifest::builder(name, synopsis);
        m.execution_scope = scope.clone();
        m.authorization_policy = *policy;
        guard.register(m);
    }
}
