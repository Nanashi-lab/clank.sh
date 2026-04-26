pub mod confirmation;
pub mod global;
pub mod policy;
pub mod redaction_rules;
pub mod secrets;

// Re-export key types
pub use confirmation::{ConfirmationPrompt, ConfirmationResult};
pub use global::{
    AuthState, auth_state, init_auth, reset_auth_for_testing, set_agent_context, try_auth,
};
pub use policy::{AuthorizationPolicy, PolicyEngine, strip_sudo_prefix};
pub use redaction_rules::{ArgPosition, RedactionRule};
pub use secrets::{SecretRedactionFilter, SecretStore};
