use crate::policy::AuthorizationPolicy;

/// Result of an authorization confirmation prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmationResult {
    /// User approved this single command.
    Approved,
    /// User approved all commands at this policy tier for the session.
    ApprovedAll,
    /// User denied the command.
    Denied,
}

/// A confirmation prompt shown to the user when a command requires authorization.
pub struct ConfirmationPrompt {
    pub command: String,
    pub policy: AuthorizationPolicy,
    pub pid: u32,
}

impl ConfirmationPrompt {
    /// Display the authorization prompt and wait for user input.
    ///
    /// Shows a Unicode styled box on stderr and reads one line from stdin.
    /// Returns Approved for "y"/"yes", ApprovedAll for "a"/"all", Denied otherwise.
    pub fn display_and_wait(&self) -> ConfirmationResult {
        let policy_name = format_policy_name(&self.policy);

        // Compute box width based on content
        let cmd_line = format!("  Command: {}", self.command);
        let policy_line = format!("  Policy:  {}", policy_name);
        let pid_line = format!("  PID:     {}", self.pid);
        let header = " Authorization Required ";

        let content_width = [
            cmd_line.len(),
            policy_line.len(),
            pid_line.len(),
            header.len() + 2,
        ]
        .into_iter()
        .max()
        .unwrap_or(30);

        // Draw the box to stderr
        let top_padding = content_width.saturating_sub(header.len() + 2);
        let top_right = "\u{2500}".repeat(top_padding);
        eprintln!("\u{250c}\u{2500}{header}\u{2500}{top_right}\u{2510}");
        eprintln!("\u{2502}{cmd_line}");
        eprintln!("\u{2502}{policy_line}");
        eprintln!("\u{2502}{pid_line}");
        let bottom = "\u{2500}".repeat(content_width + 2);
        eprintln!("\u{2514}{bottom}\u{2518}");
        eprint!("  (y)es / (n)o / (a)ll > ");

        // Read user response
        let mut input = String::new();
        let result = std::io::stdin().read_line(&mut input);
        let response = match result {
            Ok(0) | Err(_) => return ConfirmationResult::Denied, // EOF or error
            Ok(_) => input.trim().to_lowercase(),
        };

        match response.as_str() {
            "y" | "yes" => ConfirmationResult::Approved,
            "a" | "all" => ConfirmationResult::ApprovedAll,
            _ => ConfirmationResult::Denied,
        }
    }
}

/// Format a policy tier as a human-readable name.
pub fn format_policy_name(policy: &AuthorizationPolicy) -> &'static str {
    match policy {
        AuthorizationPolicy::Allow => "allow",
        AuthorizationPolicy::Confirm => "confirm",
        AuthorizationPolicy::SudoOnly => "sudo-only",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_result_variants() {
        assert_ne!(ConfirmationResult::Approved, ConfirmationResult::Denied);
        assert_ne!(
            ConfirmationResult::Approved,
            ConfirmationResult::ApprovedAll
        );
        assert_ne!(ConfirmationResult::Denied, ConfirmationResult::ApprovedAll);
    }

    #[test]
    fn format_policy_names() {
        assert_eq!(format_policy_name(&AuthorizationPolicy::Allow), "allow");
        assert_eq!(format_policy_name(&AuthorizationPolicy::Confirm), "confirm");
        assert_eq!(
            format_policy_name(&AuthorizationPolicy::SudoOnly),
            "sudo-only"
        );
    }
}
