use std::collections::HashSet;
use std::sync::{Arc, OnceLock, RwLock};

use crate::policy::{AuthorizationPolicy, PolicyEngine};
use crate::secrets::SecretStore;

/// Global auth state holding secret store, policy engine, and session approvals.
pub struct AuthState {
    pub secrets: SecretStore,
    pub policy_engine: PolicyEngine,
    pub session_approvals: HashSet<AuthorizationPolicy>,
    pub is_agent_context: bool,
}

/// Global auth state backing store.
/// Uses `RwLock<Option<...>>` to support test resets (OnceLock is truly set-once).
static AUTH_STATE: OnceLock<RwLock<Option<Arc<RwLock<AuthState>>>>> = OnceLock::new();

fn get_backing() -> &'static RwLock<Option<Arc<RwLock<AuthState>>>> {
    AUTH_STATE.get_or_init(|| RwLock::new(None))
}

/// Initialize the global auth state. Call once at shell startup.
///
/// If auth is already initialized, this is a no-op (idempotent).
pub fn init_auth() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.is_some() {
        return;
    }
    let state = Arc::new(RwLock::new(AuthState {
        secrets: SecretStore::new(),
        policy_engine: PolicyEngine::new(),
        session_approvals: HashSet::new(),
        is_agent_context: false,
    }));
    *guard = Some(state);
}

/// Try to get a reference to the global auth state.
///
/// Returns `None` if `init_auth()` has not been called yet.
pub fn try_auth() -> Option<Arc<RwLock<AuthState>>> {
    let backing = get_backing();
    let guard = backing
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().cloned()
}

/// Get a reference to the global auth state.
///
/// # Panics
/// Panics if `init_auth()` has not been called.
pub fn auth_state() -> Arc<RwLock<AuthState>> {
    try_auth().expect("auth_state() called before init_auth()")
}

/// Set the agent context flag on the global auth state.
///
/// When `is_agent` is true, sudo override is denied -- agents (AI tool_use)
/// cannot bypass authorization. Called by the AI tool_use execution path.
pub fn set_agent_context(is_agent: bool) {
    if let Some(state) = try_auth() {
        let mut guard = state.write().unwrap_or_else(|p| p.into_inner());
        guard.is_agent_context = is_agent;
    }
}

/// Mutex to serialize tests that touch global auth state.
/// All tests that call `init_auth()` or `reset_auth_for_testing()` must hold this lock.
#[cfg(test)]
pub static TEST_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Reset the global auth state for testing.
/// This allows tests to call `init_auth()` again.
pub fn reset_auth_for_testing() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn try_auth_returns_none_before_init() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_auth_for_testing();
        assert!(try_auth().is_none());
    }

    #[test]
    fn init_then_auth_state_returns_valid() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_auth_for_testing();
        init_auth();
        let state = auth_state();
        let guard = state.read().unwrap();
        assert_eq!(guard.secrets.count(), 0);
        reset_auth_for_testing();
    }

    #[test]
    fn try_auth_returns_some_after_init() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_auth_for_testing();
        init_auth();
        assert!(try_auth().is_some());
        reset_auth_for_testing();
    }

    #[test]
    fn reset_allows_reinit() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_auth_for_testing();
        init_auth();
        assert!(try_auth().is_some());

        reset_auth_for_testing();
        assert!(try_auth().is_none());

        init_auth();
        assert!(try_auth().is_some());
        reset_auth_for_testing();
    }

    #[test]
    fn session_approvals_and_agent_context() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_auth_for_testing();
        init_auth();

        // Session approvals start empty
        {
            let state = auth_state();
            let guard = state.read().unwrap();
            assert!(guard.session_approvals.is_empty());
            assert!(!guard.is_agent_context);
        }

        // Insert a session approval
        {
            let state = auth_state();
            let mut guard = state.write().unwrap();
            guard
                .session_approvals
                .insert(crate::policy::AuthorizationPolicy::Confirm);
        }

        // Verify it persists
        {
            let state = auth_state();
            let guard = state.read().unwrap();
            assert!(
                guard
                    .session_approvals
                    .contains(&crate::policy::AuthorizationPolicy::Confirm)
            );
        }

        // Test set_agent_context
        set_agent_context(true);
        {
            let state = auth_state();
            let guard = state.read().unwrap();
            assert!(guard.is_agent_context);
        }
        set_agent_context(false);
        {
            let state = auth_state();
            let guard = state.read().unwrap();
            assert!(!guard.is_agent_context);
        }

        reset_auth_for_testing();
    }

    #[test]
    fn init_is_idempotent() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_auth_for_testing();
        init_auth();

        // Set a secret in first init
        {
            let state = auth_state();
            let mut guard = state.write().unwrap();
            guard.secrets.set("KEY".to_string(), "val".to_string());
        }

        // Second init should be no-op
        init_auth();

        // Secret should still be there
        {
            let state = auth_state();
            let guard = state.read().unwrap();
            assert_eq!(guard.secrets.get("KEY"), Some("val"));
        }

        reset_auth_for_testing();
    }
}
