use clank_auth::{AuthorizationPolicy, RedactionRule};
use serde::{Deserialize, Serialize};

/// Execution scope for a command, determining where it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionScope {
    /// Runs in the parent shell process (e.g., cd, export).
    ParentShell,
    /// Runs as shell-internal logic (e.g., context, help).
    ShellInternal,
    /// Runs as a subprocess (e.g., ls, grep).
    Subprocess,
}

/// A manifest describing a command's metadata, authorization, and help info.
///
/// Every builtin and registered command has a manifest that drives help generation,
/// authorization checks, and AI tool definitions (Phase 7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandManifest {
    pub name: String,
    pub synopsis: String,
    pub execution_scope: ExecutionScope,
    pub subcommands: Vec<CommandManifest>,
    pub input_schema: Option<String>,
    pub output_schema: Option<String>,
    pub authorization_policy: AuthorizationPolicy,
    pub redaction_rules: Vec<RedactionRule>,
    pub help_text: String,
}

impl CommandManifest {
    /// Create a new manifest with sensible defaults.
    ///
    /// Defaults: Allow policy, ShellInternal scope, empty subcommands/schemas/help.
    pub fn builder(name: impl Into<String>, synopsis: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            synopsis: synopsis.into(),
            execution_scope: ExecutionScope::ShellInternal,
            subcommands: Vec::new(),
            input_schema: None,
            output_schema: None,
            authorization_policy: AuthorizationPolicy::Allow,
            redaction_rules: Vec::new(),
            help_text: String::new(),
        }
    }

    /// Add a subcommand to this manifest (builder pattern).
    pub fn with_subcommand(mut self, sub: CommandManifest) -> Self {
        self.subcommands.push(sub);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_sets_defaults() {
        let m = CommandManifest::builder("test", "A test command");
        assert_eq!(m.name, "test");
        assert_eq!(m.synopsis, "A test command");
        assert_eq!(m.execution_scope, ExecutionScope::ShellInternal);
        assert!(m.subcommands.is_empty());
        assert!(m.input_schema.is_none());
        assert!(m.output_schema.is_none());
        assert_eq!(m.authorization_policy, AuthorizationPolicy::Allow);
        assert!(m.redaction_rules.is_empty());
        assert!(m.help_text.is_empty());
    }

    #[test]
    fn with_subcommand_adds_subcommand() {
        let sub = CommandManifest::builder("sub", "A subcommand");
        let parent = CommandManifest::builder("parent", "A parent").with_subcommand(sub);
        assert_eq!(parent.subcommands.len(), 1);
        assert_eq!(parent.subcommands[0].name, "sub");
    }

    #[test]
    fn manifest_serializes_to_json() {
        let m = CommandManifest::builder("test", "A test command");
        let json = serde_json::to_string(&m).expect("serialize failed");
        assert!(json.contains("\"name\":\"test\""));
        assert!(json.contains("\"authorization_policy\":\"Allow\""));

        // Round-trip
        let deserialized: CommandManifest =
            serde_json::from_str(&json).expect("deserialize failed");
        assert_eq!(deserialized.name, "test");
    }
}
