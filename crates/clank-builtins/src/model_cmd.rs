use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::{Parser, Subcommand};
use std::io::Write;

use crate::clank_cmd::ClankError;

/// The model builtin for managing AI model providers and configuration.
#[derive(Parser, Debug)]
#[command(name = "model", disable_help_flag = true)]
pub struct ModelCommand {
    #[command(subcommand)]
    subcommand: ModelSubcommand,
}

/// Subcommands for the model builtin.
#[derive(Subcommand, Debug)]
pub enum ModelSubcommand {
    /// List available models from all configured providers
    List,
    /// Add a provider with API key
    Add {
        /// Provider name: anthropic, openai, openrouter
        provider: String,
        /// API key
        #[arg(long)]
        key: String,
    },
    /// Remove a provider
    Remove {
        /// Provider name
        provider: String,
    },
    /// Set the default model
    Default {
        /// Model alias or full ID
        model: String,
    },
    /// Show model details
    Info {
        /// Model alias or full ID
        model: String,
    },
}

/// Valid provider names.
const VALID_PROVIDERS: &[&str] = &["anthropic", "openai", "openrouter"];

impl ManifestProvider for ModelCommand {
    fn manifest() -> CommandManifest {
        let mut m =
            CommandManifest::builder("model", "Manage AI model providers and configuration");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "List, add, remove providers and set default models.".to_string();
        m = m
            .with_subcommand(CommandManifest::builder(
                "list",
                "List available models from all configured providers",
            ))
            .with_subcommand(CommandManifest::builder(
                "add",
                "Add a provider with API key",
            ))
            .with_subcommand(CommandManifest::builder("remove", "Remove a provider"))
            .with_subcommand(CommandManifest::builder("default", "Set the default model"))
            .with_subcommand(CommandManifest::builder("info", "Show model details"));
        m
    }
}

impl builtins::Command for ModelCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        match &self.subcommand {
            ModelSubcommand::List => handle_list(context),
            ModelSubcommand::Add { provider, key } => handle_add(context, provider, key),
            ModelSubcommand::Remove { provider } => handle_remove(context, provider),
            ModelSubcommand::Default { model } => handle_default(context, model),
            ModelSubcommand::Info { model } => handle_info(context, model),
        }
    }
}

fn handle_list(context: ExecutionContext<'_>) -> Result<ExecutionResult, ClankError> {
    let config = clank_ai::AskConfig::load();

    if config.providers.is_empty() {
        writeln!(context.stdout(), "No providers configured.")?;
        writeln!(context.stdout())?;
        writeln!(context.stdout(), "Set up a provider with:")?;
        writeln!(
            context.stdout(),
            "  model add anthropic --key $ANTHROPIC_API_KEY"
        )?;
        writeln!(context.stdout(), "  model add openai --key $OPENAI_API_KEY")?;
        writeln!(
            context.stdout(),
            "  model add openrouter --key $OPENROUTER_API_KEY"
        )?;
        return Ok(ExecutionResult::success());
    }

    let default_model = config.default_model.as_deref().unwrap_or("");

    writeln!(
        context.stdout(),
        "{:<14} {:<40} Default",
        "Provider",
        "Model"
    )?;

    // Sort providers for deterministic output.
    let mut provider_names: Vec<&String> = config.providers.keys().collect();
    provider_names.sort();

    for pname in provider_names {
        let pconfig = &config.providers[pname];
        if let Some(provider) = clank_ai::create_provider(pname, &pconfig.api_key) {
            for model in provider.available_models() {
                let is_default = if model.id == default_model { "*" } else { "" };
                writeln!(
                    context.stdout(),
                    "{:<14} {:<40} {}",
                    model.provider,
                    model.id,
                    is_default
                )?;
            }
        }
    }

    Ok(ExecutionResult::success())
}

fn handle_add(
    context: ExecutionContext<'_>,
    provider: &str,
    key: &str,
) -> Result<ExecutionResult, ClankError> {
    if !VALID_PROVIDERS.contains(&provider) {
        writeln!(
            context.stderr(),
            "Unknown provider: {}. Valid providers: {}",
            provider,
            VALID_PROVIDERS.join(", ")
        )?;
        return Ok(ExecutionResult::new(1));
    }

    let mut config = clank_ai::AskConfig::load();
    config.providers.insert(
        provider.to_string(),
        clank_ai::ProviderConfig {
            api_key: key.to_string(),
            base_url: None,
        },
    );

    if let Err(e) = config.save() {
        writeln!(context.stderr(), "Failed to save config: {}", e)?;
        return Ok(ExecutionResult::new(1));
    }

    // Refresh in-memory AI state so `ask` picks up the new provider immediately
    clank_ai::refresh_ai_state();

    // Register the API key as a secret so the transcript redaction filter catches it
    if let Some(auth) = clank_auth::try_auth() {
        let mut guard = auth.write().unwrap_or_else(|p| p.into_inner());
        let secret_name = format!("{}_API_KEY", provider.to_uppercase());
        guard.secrets.set(secret_name, key.to_string());
    }

    writeln!(context.stdout(), "Added provider: {}", provider)?;
    Ok(ExecutionResult::success())
}

fn handle_remove(
    context: ExecutionContext<'_>,
    provider: &str,
) -> Result<ExecutionResult, ClankError> {
    let mut config = clank_ai::AskConfig::load();

    if config.providers.remove(provider).is_none() {
        writeln!(context.stderr(), "Provider not configured: {}", provider)?;
        return Ok(ExecutionResult::new(1));
    }

    // If the removed provider was the default, clear default.
    if let Some(ref dm) = config.default_model {
        let dm_provider = clank_ai::provider_for_model(dm);
        if dm_provider == provider {
            config.default_model = None;
        }
    }

    if let Err(e) = config.save() {
        writeln!(context.stderr(), "Failed to save config: {}", e)?;
        return Ok(ExecutionResult::new(1));
    }

    // Refresh in-memory AI state so `ask` sees the removal immediately
    clank_ai::refresh_ai_state();

    writeln!(context.stdout(), "Removed provider: {}", provider)?;
    Ok(ExecutionResult::success())
}

fn handle_default(
    context: ExecutionContext<'_>,
    model_alias: &str,
) -> Result<ExecutionResult, ClankError> {
    let config = clank_ai::AskConfig::load();
    let resolved = clank_ai::resolve_alias(model_alias);

    // Validate: find a configured provider that claims this model.
    let mut found_provider = None;
    for (pname, pconfig) in &config.providers {
        if let Some(provider) = clank_ai::create_provider(pname, &pconfig.api_key)
            && provider.resolve_model(&resolved).is_some()
        {
            found_provider = Some(pname.clone());
            break;
        }
    }

    let provider_name = match found_provider {
        Some(p) => p,
        None => {
            writeln!(
                context.stderr(),
                "Unknown model: {}. No configured provider recognizes it.",
                model_alias
            )?;
            return Ok(ExecutionResult::new(1));
        }
    };

    let mut config = config;
    config.default_model = Some(resolved.clone());

    if let Err(e) = config.save() {
        writeln!(context.stderr(), "Failed to save config: {}", e)?;
        return Ok(ExecutionResult::new(1));
    }

    // Refresh in-memory AI state so `ask` uses the new default immediately
    clank_ai::refresh_ai_state();

    writeln!(
        context.stdout(),
        "Default model set to {} ({})",
        resolved,
        provider_name
    )?;
    Ok(ExecutionResult::success())
}

fn handle_info(
    context: ExecutionContext<'_>,
    model_alias: &str,
) -> Result<ExecutionResult, ClankError> {
    let config = clank_ai::AskConfig::load();
    let resolved = clank_ai::resolve_alias(model_alias);

    // Find the provider and model info.
    for (pname, pconfig) in &config.providers {
        if let Some(provider) = clank_ai::create_provider(pname, &pconfig.api_key)
            && provider.resolve_model(&resolved).is_some()
        {
            // Find the model info in available_models.
            let model_info = provider
                .available_models()
                .into_iter()
                .find(|m| m.id == resolved);

            let is_default = config
                .default_model
                .as_deref()
                .map(|dm| dm == resolved)
                .unwrap_or(false);

            writeln!(context.stdout(), "Model: {}", resolved)?;
            writeln!(context.stdout(), "Provider: {}", pname)?;
            if let Some(info) = model_info
                && let Some(ctx_win) = info.context_window
            {
                writeln!(
                    context.stdout(),
                    "Context window: {}",
                    format_number(ctx_win)
                )?;
            }
            writeln!(
                context.stdout(),
                "Default: {}",
                if is_default { "yes" } else { "no" }
            )?;

            return Ok(ExecutionResult::success());
        }
    }

    writeln!(
        context.stderr(),
        "Unknown model: {}. No configured provider recognizes it.",
        model_alias
    )?;
    Ok(ExecutionResult::new(1))
}

/// Format a number with thousands separators.
fn format_number(n: u32) -> String {
    let s = n.to_string();
    let mut result = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.push(',');
        }
        result.push(c);
    }
    result.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_has_correct_name() {
        let m = ModelCommand::manifest();
        assert_eq!(m.name, "model");
    }

    #[test]
    fn manifest_has_shell_internal_scope() {
        let m = ModelCommand::manifest();
        assert_eq!(m.execution_scope, ExecutionScope::ShellInternal);
    }

    #[test]
    fn manifest_has_allow_policy() {
        let m = ModelCommand::manifest();
        assert_eq!(
            m.authorization_policy,
            clank_auth::AuthorizationPolicy::Allow
        );
    }

    #[test]
    fn manifest_has_five_subcommands() {
        let m = ModelCommand::manifest();
        assert_eq!(m.subcommands.len(), 5);
        let names: Vec<&str> = m.subcommands.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"list"));
        assert!(names.contains(&"add"));
        assert!(names.contains(&"remove"));
        assert!(names.contains(&"default"));
        assert!(names.contains(&"info"));
    }

    #[test]
    fn valid_providers_list() {
        assert!(VALID_PROVIDERS.contains(&"anthropic"));
        assert!(VALID_PROVIDERS.contains(&"openai"));
        assert!(VALID_PROVIDERS.contains(&"openrouter"));
        assert!(!VALID_PROVIDERS.contains(&"gemini"));
    }

    #[test]
    fn format_number_with_commas() {
        assert_eq!(format_number(200_000), "200,000");
        assert_eq!(format_number(128_000), "128,000");
        assert_eq!(format_number(1_000_000), "1,000,000");
        assert_eq!(format_number(42), "42");
    }

    // Config-based tests using tempfile for isolation.

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn add_writes_provider_config() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("ask.toml");

        let mut config = clank_ai::AskConfig::default();
        config.providers.insert(
            "anthropic".to_string(),
            clank_ai::ProviderConfig {
                api_key: "sk-test".to_string(),
                base_url: None,
            },
        );
        config.save_to(path.clone()).unwrap();

        let loaded = clank_ai::AskConfig::load_from(path);
        assert_eq!(loaded.providers.len(), 1);
        assert_eq!(loaded.providers["anthropic"].api_key, "sk-test");
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn remove_clears_default_if_same_provider() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("ask.toml");

        let mut config = clank_ai::AskConfig::default();
        config.providers.insert(
            "anthropic".to_string(),
            clank_ai::ProviderConfig {
                api_key: "sk-test".to_string(),
                base_url: None,
            },
        );
        config.default_model = Some("claude-sonnet-4-6".to_string());
        config.save_to(path.clone()).unwrap();

        // Simulate remove: remove provider, clear default if same provider.
        let mut loaded = clank_ai::AskConfig::load_from(path.clone());
        loaded.providers.remove("anthropic");
        if let Some(ref dm) = loaded.default_model
            && clank_ai::provider_for_model(dm) == "anthropic"
        {
            loaded.default_model = None;
        }
        loaded.save_to(path.clone()).unwrap();

        let final_config = clank_ai::AskConfig::load_from(path);
        assert!(final_config.providers.is_empty());
        assert!(final_config.default_model.is_none());
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn default_resolves_alias_and_persists() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("ask.toml");

        let mut config = clank_ai::AskConfig::default();
        config.providers.insert(
            "anthropic".to_string(),
            clank_ai::ProviderConfig {
                api_key: "sk-test".to_string(),
                base_url: None,
            },
        );
        config.save_to(path.clone()).unwrap();

        // Simulate default: resolve alias, validate, persist.
        let resolved = clank_ai::resolve_alias("sonnet");
        assert_eq!(resolved, "claude-sonnet-4-6");

        let mut config = clank_ai::AskConfig::load_from(path.clone());
        config.default_model = Some(resolved);
        config.save_to(path.clone()).unwrap();

        let loaded = clank_ai::AskConfig::load_from(path);
        assert_eq!(loaded.default_model, Some("claude-sonnet-4-6".to_string()));
    }

    #[test]
    fn invalid_provider_rejected() {
        assert!(!VALID_PROVIDERS.contains(&"gemini"));
        assert!(!VALID_PROVIDERS.contains(&"cohere"));
    }

    #[test]
    fn create_provider_for_configured_providers() {
        // Verify create_provider works for all valid names.
        for name in VALID_PROVIDERS {
            let p = clank_ai::create_provider(name, "test-key");
            assert!(p.is_some(), "create_provider failed for {}", name);
            assert_eq!(p.unwrap().name(), *name);
        }
    }

    #[test]
    fn model_info_shows_context_window() {
        // Create provider and check model info for a known model.
        let p = clank_ai::create_provider("anthropic", "test-key").unwrap();
        let models = p.available_models();
        let sonnet = models.iter().find(|m| m.id.contains("sonnet")).unwrap();
        assert_eq!(sonnet.context_window, Some(200_000));
    }
}
