use crate::manifest::CommandManifest;

/// Generate extended man-page-style text from a manifest.
///
/// Output is plain text (no ANSI colors) for WASM safety.
pub fn generate_man(manifest: &CommandManifest) -> String {
    let mut out = String::new();

    // NAME
    out.push_str("NAME\n");
    out.push_str(&format!("    {} - {}\n", manifest.name, manifest.synopsis));

    // SYNOPSIS
    out.push_str("\nSYNOPSIS\n");
    if manifest.subcommands.is_empty() {
        out.push_str(&format!("    {} [options]\n", manifest.name));
    } else {
        out.push_str(&format!("    {} <subcommand> [options]\n", manifest.name));
    }

    // DESCRIPTION
    out.push_str("\nDESCRIPTION\n");
    if manifest.help_text.is_empty() {
        out.push_str("    No description available.\n");
    } else {
        for line in manifest.help_text.lines() {
            out.push_str(&format!("    {}\n", line));
        }
    }

    // SUBCOMMANDS
    if !manifest.subcommands.is_empty() {
        out.push_str("\nSUBCOMMANDS\n");
        for sub in &manifest.subcommands {
            out.push_str(&format!("    {}\n", sub.name));
            out.push_str(&format!("        {}\n", sub.synopsis));
            if !sub.help_text.is_empty() {
                out.push_str(&format!("        {}\n", sub.help_text));
            }
        }
    }

    // OPTIONS
    out.push_str("\nOPTIONS\n");
    out.push_str("    See --help for available options.\n");

    // AUTHORIZATION
    out.push_str("\nAUTHORIZATION\n");
    out.push_str(&format!("    {:?}\n", manifest.authorization_policy));

    // SEE ALSO
    out.push_str("\nSEE ALSO\n");
    out.push_str("    clank(1)\n");

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::CommandManifest;

    #[test]
    fn man_includes_required_sections() {
        let m = CommandManifest::builder("test", "A test command");
        let man = generate_man(&m);
        assert!(man.contains("NAME"));
        assert!(man.contains("test - A test command"));
        assert!(man.contains("SYNOPSIS"));
        assert!(man.contains("DESCRIPTION"));
        assert!(man.contains("AUTHORIZATION"));
        assert!(man.contains("Allow"));
        assert!(man.contains("SEE ALSO"));
        assert!(man.contains("clank(1)"));
    }

    #[test]
    fn man_includes_subcommands_section() {
        let mut sub = CommandManifest::builder("show", "Show details");
        sub.help_text = "Displays detailed information.".to_string();
        let parent = CommandManifest::builder("context", "Manage context").with_subcommand(sub);
        let man = generate_man(&parent);
        assert!(man.contains("SUBCOMMANDS"));
        assert!(man.contains("show"));
        assert!(man.contains("Show details"));
        assert!(man.contains("Displays detailed information."));
    }

    #[test]
    fn man_omits_subcommands_when_none() {
        let m = CommandManifest::builder("echo", "Echo text");
        let man = generate_man(&m);
        assert!(!man.contains("SUBCOMMANDS"));
    }
}
