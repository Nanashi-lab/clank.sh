use std::sync::{Arc, OnceLock, RwLock};

use crate::config::AskConfig;

/// Global AI state, holding configuration and defaults.
pub struct AiState {
    pub config: AskConfig,
    pub default_provider: String,
    pub default_model: String,
}

/// Global AI state backing store.
/// Uses `OnceLock<RwLock<Option<Arc<T>>>>` pattern matching clank-vfs, clank-process, etc.
static AI_STATE: OnceLock<RwLock<Option<Arc<AiState>>>> = OnceLock::new();

fn get_backing() -> &'static RwLock<Option<Arc<AiState>>> {
    AI_STATE.get_or_init(|| RwLock::new(None))
}

/// Initialize the global AI state. Call once at shell startup.
///
/// If already initialized, this is a no-op (idempotent).
pub fn init_ai_state(config: AskConfig, default_provider: String, default_model: String) {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.is_some() {
        return;
    }
    let state = Arc::new(AiState {
        config,
        default_provider,
        default_model,
    });
    *guard = Some(state);
}

/// Try to get a reference to the global AI state.
///
/// Returns `None` if `init_ai_state()` has not been called yet.
pub fn try_ai_state() -> Option<Arc<AiState>> {
    let backing = get_backing();
    let guard = backing
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().cloned()
}

/// Get a reference to the global AI state.
///
/// # Panics
/// Panics if `init_ai_state()` has not been called.
pub fn ai_state() -> Arc<AiState> {
    try_ai_state().expect("ai_state() called before init_ai_state()")
}

/// Update the global AI state with new values.
///
/// Unlike `init_ai_state()` which is a no-op if already initialized,
/// this replaces the current state. Use after `model add`, `model default`,
/// or any operation that changes the AI configuration at runtime.
pub fn update_ai_state(config: AskConfig, default_provider: String, default_model: String) {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let state = Arc::new(AiState {
        config,
        default_provider,
        default_model,
    });
    *guard = Some(state);
}

/// Reload AI state from disk config and environment variables.
///
/// Call after `model add`, `model default`, `model remove`, or any operation
/// that changes the persisted AI configuration. Re-reads ask.toml and env vars,
/// then replaces the in-memory state.
pub fn refresh_ai_state() {
    let config = AskConfig::load();

    // Discover providers: config takes precedence, then env vars
    let mut providers: Vec<(String, String)> = Vec::new();
    for (name, pc) in &config.providers {
        providers.push((name.clone(), pc.api_key.clone()));
    }
    let env_providers = [
        ("anthropic", "ANTHROPIC_API_KEY"),
        ("openai", "OPENAI_API_KEY"),
        ("openrouter", "OPENROUTER_API_KEY"),
    ];
    for (name, env_var) in &env_providers {
        if !providers.iter().any(|(n, _)| n == name)
            && let Ok(key) = std::env::var(env_var)
            && !key.is_empty()
        {
            providers.push((name.to_string(), key));
        }
    }

    // Determine default model and provider
    let (default_provider, default_model) = if let Some(ref model) = config.default_model {
        let resolved = crate::resolve_alias(model);
        let provider = crate::provider_for_model(&resolved).to_string();
        (provider, resolved)
    } else if providers.iter().any(|(n, _)| n == "anthropic") {
        ("anthropic".to_string(), "claude-sonnet-4-6".to_string())
    } else if let Some((name, _)) = providers.first() {
        let model = match name.as_str() {
            "openai" => "gpt-4o".to_string(),
            "openrouter" => "gpt-4o".to_string(),
            _ => "unknown".to_string(),
        };
        (name.clone(), model)
    } else {
        ("none".to_string(), "none".to_string())
    };

    update_ai_state(config, default_provider, default_model);
}

/// Reset the global AI state for testing.
/// This allows tests to call `init_ai_state()` again.
pub fn reset_ai_state_for_testing() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests must serialize because they share the global singleton.
    use std::sync::Mutex;
    static TEST_MUTEX: Mutex<()> = Mutex::new(());

    #[test]
    fn try_ai_state_returns_none_before_init() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_ai_state_for_testing();
        assert!(try_ai_state().is_none());
    }

    #[test]
    fn init_and_access() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_ai_state_for_testing();

        init_ai_state(
            AskConfig::default(),
            "anthropic".to_string(),
            "sonnet".to_string(),
        );

        let state = ai_state();
        assert_eq!(state.default_provider, "anthropic");
        assert_eq!(state.default_model, "sonnet");
    }

    #[test]
    fn init_is_idempotent() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_ai_state_for_testing();

        init_ai_state(
            AskConfig::default(),
            "anthropic".to_string(),
            "sonnet".to_string(),
        );
        // Second call is a no-op -- should not panic or change values.
        init_ai_state(
            AskConfig::default(),
            "openai".to_string(),
            "gpt-4o".to_string(),
        );

        let state = ai_state();
        assert_eq!(state.default_provider, "anthropic");
    }

    #[test]
    fn reset_allows_reinit() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_ai_state_for_testing();

        init_ai_state(
            AskConfig::default(),
            "anthropic".to_string(),
            "sonnet".to_string(),
        );
        reset_ai_state_for_testing();
        assert!(try_ai_state().is_none());

        init_ai_state(
            AskConfig::default(),
            "openai".to_string(),
            "gpt-4o".to_string(),
        );
        let state = ai_state();
        assert_eq!(state.default_provider, "openai");
    }
}
