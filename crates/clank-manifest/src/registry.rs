use std::collections::BTreeMap;

use crate::manifest::CommandManifest;

/// Registry of command manifests, keyed by command name.
///
/// Uses BTreeMap for deterministic iteration order (sorted by name).
pub struct ManifestRegistry {
    commands: BTreeMap<String, CommandManifest>,
}

impl Default for ManifestRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ManifestRegistry {
    pub fn new() -> Self {
        Self {
            commands: BTreeMap::new(),
        }
    }

    /// Register a command manifest. Keyed by `manifest.name`.
    pub fn register(&mut self, manifest: CommandManifest) {
        self.commands.insert(manifest.name.clone(), manifest);
    }

    /// Look up a manifest by command name.
    pub fn get(&self, name: &str) -> Option<&CommandManifest> {
        self.commands.get(name)
    }

    /// Look up a subcommand within a parent command.
    ///
    /// Returns `None` if the parent doesn't exist or the subcommand isn't found.
    pub fn get_subcommand(&self, name: &str, sub: &str) -> Option<&CommandManifest> {
        let parent = self.commands.get(name)?;
        parent.subcommands.iter().find(|s| s.name == sub)
    }

    /// Check if a command is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.commands.contains_key(name)
    }

    /// Iterate all top-level manifests in sorted order.
    pub fn all(&self) -> impl Iterator<Item = &CommandManifest> {
        self.commands.values()
    }

    /// Iterate all registered command names in sorted order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.commands.keys().map(|s| s.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_manifest(name: &str) -> CommandManifest {
        CommandManifest::builder(name, format!("{name} synopsis"))
    }

    #[test]
    fn register_and_get_roundtrip() {
        let mut reg = ManifestRegistry::new();
        reg.register(make_manifest("echo"));
        let m = reg.get("echo").unwrap();
        assert_eq!(m.name, "echo");
        assert_eq!(m.synopsis, "echo synopsis");
    }

    #[test]
    fn get_returns_none_for_unknown() {
        let reg = ManifestRegistry::new();
        assert!(reg.get("nonexistent").is_none());
    }

    #[test]
    fn get_subcommand_resolves_nested() {
        let mut reg = ManifestRegistry::new();
        let sub = CommandManifest::builder("show", "Show context");
        let parent = CommandManifest::builder("context", "Manage context").with_subcommand(sub);
        reg.register(parent);

        let found = reg.get_subcommand("context", "show").unwrap();
        assert_eq!(found.name, "show");
    }

    #[test]
    fn get_subcommand_returns_none_for_unknown_sub() {
        let mut reg = ManifestRegistry::new();
        reg.register(make_manifest("context"));
        assert!(reg.get_subcommand("context", "nonexistent").is_none());
    }

    #[test]
    fn contains_true_for_registered() {
        let mut reg = ManifestRegistry::new();
        reg.register(make_manifest("cd"));
        assert!(reg.contains("cd"));
    }

    #[test]
    fn contains_false_for_unregistered() {
        let reg = ManifestRegistry::new();
        assert!(!reg.contains("cd"));
    }

    #[test]
    fn all_returns_sorted() {
        let mut reg = ManifestRegistry::new();
        reg.register(make_manifest("zebra"));
        reg.register(make_manifest("alpha"));
        reg.register(make_manifest("middle"));

        let names: Vec<&str> = reg.all().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "middle", "zebra"]);
    }

    #[test]
    fn names_returns_sorted() {
        let mut reg = ManifestRegistry::new();
        reg.register(make_manifest("zebra"));
        reg.register(make_manifest("alpha"));

        let names: Vec<&str> = reg.names().collect();
        assert_eq!(names, vec!["alpha", "zebra"]);
    }
}
