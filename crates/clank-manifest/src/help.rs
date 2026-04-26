use crate::manifest::CommandManifest;

/// Generate compact help text from a manifest.
///
/// Output is plain text (no ANSI colors) for WASM safety.
pub fn generate_help(manifest: &CommandManifest) -> String {
    let mut out = String::new();

    // Header
    out.push_str(&format!("{} - {}\n", manifest.name, manifest.synopsis));
    out.push('\n');

    // Usage
    if manifest.subcommands.is_empty() {
        out.push_str(&format!("Usage: {} [options]\n", manifest.name));
    } else {
        out.push_str(&format!(
            "Usage: {} <subcommand> [options]\n",
            manifest.name
        ));
    }

    // Help text body
    if !manifest.help_text.is_empty() {
        out.push('\n');
        out.push_str(&manifest.help_text);
        out.push('\n');
    }

    // Subcommands
    if !manifest.subcommands.is_empty() {
        out.push('\n');
        out.push_str("Subcommands:\n");
        for sub in &manifest.subcommands {
            out.push_str(&format!("  {:<16}  {}\n", sub.name, sub.synopsis));
        }
    }

    // Footer metadata
    out.push('\n');
    out.push_str(&format!("Scope: {:?}\n", manifest.execution_scope));
    out.push_str(&format!(
        "Authorization: {:?}\n",
        manifest.authorization_policy
    ));

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::CommandManifest;

    #[test]
    fn help_includes_name_synopsis_scope_authorization() {
        let m = CommandManifest::builder("test", "A test command");
        let help = generate_help(&m);
        assert!(help.contains("test - A test command"));
        assert!(help.contains("Scope: ShellInternal"));
        assert!(help.contains("Authorization: Allow"));
    }

    #[test]
    fn help_includes_subcommands_when_present() {
        let sub = CommandManifest::builder("show", "Show details");
        let parent = CommandManifest::builder("context", "Manage context").with_subcommand(sub);
        let help = generate_help(&parent);
        assert!(help.contains("Subcommands:"));
        assert!(help.contains("show"));
        assert!(help.contains("Show details"));
        assert!(help.contains("Usage: context <subcommand> [options]"));
    }

    #[test]
    fn help_omits_subcommands_when_none() {
        let m = CommandManifest::builder("echo", "Echo text");
        let help = generate_help(&m);
        assert!(!help.contains("Subcommands:"));
        assert!(help.contains("Usage: echo [options]"));
    }
}
