use brush_builtins::{BuiltinSet, ShellBuilderExt};
use brush_core::Shell;
use std::collections::HashSet;
use std::io::Write;

/// The VFS $PATH value per VFS-07.
pub const VFS_PATH: &str = "/usr/local/bin:/usr/bin:/usr/lib/mcp/bin:/usr/lib/agents/bin:/usr/lib/prompts/bin:/usr/share/skills/*/bin";

/// Load .env files: CWD `.env` first (override), then `~/.config/clank/.env` (no overwrite).
///
/// CWD .env takes precedence because `from_path_override` sets vars unconditionally,
/// and the config dir file uses `from_path` which does not overwrite existing vars.
/// Missing files are silently ignored.
pub fn load_env_files() {
    // CWD .env -- override mode so it always sets vars
    let cwd_env = std::path::PathBuf::from(".env");
    let _ = dotenvy::from_path_override(&cwd_env);

    // ~/.config/clank/.env -- no-overwrite mode (CWD values take precedence)
    let config_env = dirs::config_dir()
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()))
                .join(".config")
        })
        .join("clank")
        .join(".env");
    let _ = dotenvy::from_path(&config_env);
}

/// Initialize AI state by discovering providers from config and environment.
///
/// Loads AskConfig from ask.toml, discovers providers from config and env vars,
/// determines default model/provider, and calls init_ai_state().
///
/// Idempotent via OnceLock inside init_ai_state().
pub fn init_ai_for_shell() {
    // refresh_ai_state handles all the config loading and provider discovery.
    // For initial setup, we use it directly since update_ai_state works whether
    // or not init_ai_state was called first.
    clank_ai::refresh_ai_state();

    // Register all provider API keys as secrets for transcript redaction
    if let Some(state) = clank_ai::try_ai_state()
        && let Some(auth) = clank_auth::try_auth()
    {
        let mut guard = auth.write().unwrap_or_else(|p| p.into_inner());
        for (name, pc) in &state.config.providers {
            let secret_name = format!("{}_API_KEY", name.to_uppercase());
            guard.secrets.set(secret_name, pc.api_key.clone());
        }
    }
}

/// Initialize auth state and register the secret redaction filter on the transcript.
///
/// Must be called after transcript is initialized.
pub fn init_auth_for_shell() {
    clank_auth::init_auth();

    // Register SecretRedactionFilter on the transcript (replaces NoOpFilter)
    if let Some(tx) = clank_transcript::try_transcript() {
        let mut t = tx.write().unwrap_or_else(|p| p.into_inner());
        t.set_filter(Box::new(clank_auth::SecretRedactionFilter));
    }
}

/// Initialize the VFS for the shell.
///
/// Sets up the virtual filesystem with home and tmp directory mappings.
/// Should be called before shell creation or alongside process table init.
pub fn init_vfs_for_shell() {
    let home_dir = std::env::var("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("/tmp"));

    // /home/ passthrough maps to parent of $HOME so that /home/<user> resolves
    // to the real /home/<user>. e.g. $HOME=/home/chinu -> /home/ maps to /home/.
    let home_parent = home_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("/home"));

    // std::env::temp_dir() panics on wasm32-wasip2; use a VFS-local fallback.
    #[cfg(not(target_arch = "wasm32"))]
    let tmp_dir = std::env::temp_dir();
    #[cfg(target_arch = "wasm32")]
    let tmp_dir = std::path::PathBuf::from("/tmp");

    // Only init if not already initialized (avoid panics on double-init)
    if clank_vfs::try_vfs().is_none() {
        clank_vfs::init_vfs(home_parent, tmp_dir);
    }
}

/// Initialize the manifest registry and register all builtin manifests.
///
/// Encapsulates both steps: `init_manifest_registry()` + `register_manifests()`.
/// Safe to call multiple times (both are idempotent).
pub fn init_manifest_for_shell() {
    clank_manifest::init_manifest_registry();
    clank_builtins::register_manifests();
}

/// Create a non-interactive shell instance with all clank builtins registered.
///
/// This builds a shell with:
/// - Standard brush builtins (BashMode: cd, echo, export, etc.)
/// - Custom clank builtins (clank info, ls, cat, cd, pwd, ps)
/// - Shell name and version set to "clank"
/// - VFS initialized and $PATH set to VFS-07 value
#[allow(clippy::result_large_err)]
pub async fn create_shell() -> anyhow::Result<Shell> {
    // Load .env files before anything else so env vars are available
    load_env_files();

    // Initialize VFS before shell creation
    init_vfs_for_shell();

    let builder = Shell::builder()
        .default_builtins(BuiltinSet::BashMode)
        .shell_name("clank".to_string())
        .shell_version(env!("CARGO_PKG_VERSION").to_string());
    let builder = clank_builtins::register_builtins(builder);
    let mut shell = builder.build().await?;

    // Initialize auth state and register redaction filter
    init_auth_for_shell();

    // Initialize manifest registry and register all builtin manifests
    init_manifest_for_shell();

    // Initialize AI state (providers from config + env vars)
    init_ai_for_shell();

    // Set $PATH to VFS-07 value
    shell
        .env
        .update_or_add(
            "PATH",
            brush_core::variables::ShellValueLiteral::Scalar(VFS_PATH.to_string()),
            |_| Ok(()),
            brush_core::env::EnvironmentLookup::Anywhere,
            brush_core::env::EnvironmentScope::Global,
        )
        .map_err(|e| anyhow::anyhow!("failed to set PATH: {e}"))?;

    Ok(shell)
}

/// Build `CreateOptions` with clank builtins pre-registered.
///
/// Use this when you need to pass options to brush-interactive's
/// `ReedlineShell::new()`, which constructs its own Shell internally.
pub fn create_options(interactive: bool) -> brush_core::CreateOptions {
    // Load .env files before anything else so env vars are available
    load_env_files();

    // Initialize VFS before creating options
    init_vfs_for_shell();

    let mut builtins = brush_builtins::default_builtins(BuiltinSet::BashMode);
    builtins.extend(clank_builtins::builtin_registrations());

    // Initialize auth and manifest systems for interactive shell
    init_auth_for_shell();
    init_manifest_for_shell();

    // Initialize AI state (providers from config + env vars)
    init_ai_for_shell();

    brush_core::CreateOptions {
        builtins,
        interactive,
        shell_name: Some("clank".to_string()),
        shell_version: Some(env!("CARGO_PKG_VERSION").to_string()),
        no_profile: !interactive,
        no_rc: !interactive,
        ..Default::default()
    }
}

/// Expand bash-like history recall forms (`!!`, `!n`) against command history.
pub fn expand_history_recall(history: &[String], line: &str) -> Result<Option<String>, String> {
    let trimmed = line.trim();
    if trimmed == "!!" {
        return history
            .last()
            .cloned()
            .map(Some)
            .ok_or_else(|| "history: no previous command".to_string());
    }

    if let Some(index_raw) = trimmed.strip_prefix('!') {
        if index_raw.is_empty() || !index_raw.chars().all(|c| c.is_ascii_digit()) {
            return Ok(None);
        }

        let idx: usize = index_raw
            .parse()
            .map_err(|_| format!("history: invalid index `{index_raw}`"))?;
        if idx == 0 {
            return Err("history: index starts at 1".to_string());
        }

        return history
            .get(idx - 1)
            .cloned()
            .map(Some)
            .ok_or_else(|| format!("history: event not found: {idx}"));
    }

    Ok(None)
}

pub fn profile_path() -> std::path::PathBuf {
    std::env::var("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("/tmp"))
        .join(".profile")
}

/// Persist a single alias declaration to ~/.profile, append-safe and deduped per session.
pub fn persist_alias_to_profile(
    command: &str,
    written_in_session: &mut HashSet<String>,
) -> std::io::Result<bool> {
    let trimmed = command.trim();
    if !trimmed.starts_with("alias ") || !trimmed.contains('=') {
        return Ok(false);
    }
    if written_in_session.contains(trimmed) {
        return Ok(false);
    }

    let profile = profile_path();
    let mut existing = String::new();
    if let Ok(contents) = std::fs::read_to_string(&profile) {
        existing = contents;
    }
    if existing.lines().any(|line| line.trim() == trimmed) {
        written_in_session.insert(trimmed.to_string());
        return Ok(false);
    }

    if let Some(parent) = profile.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&profile)?;
    writeln!(file, "{trimmed}")?;
    written_in_session.insert(trimmed.to_string());
    Ok(true)
}
