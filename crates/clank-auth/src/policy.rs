/// Authorization policy tiers for command execution.
///
/// Commands are evaluated against these tiers before execution:
/// - Allow: command executes without any prompt
/// - Confirm: user is prompted for approval (y/n/a)
/// - SudoOnly: command requires explicit `sudo` prefix to execute
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AuthorizationPolicy {
    Allow,
    Confirm,
    SudoOnly,
}

/// Heuristic-based policy engine that resolves commands to authorization tiers.
///
/// Default tier mappings (AUTH-06):
/// - Read filesystem: Allow
/// - Write /tmp/: Allow
/// - Write ~/: Confirm
/// - Destructive (rm -rf): SudoOnly
/// - HTTP (curl, wget): Confirm
/// - Source/exec: SudoOnly
/// - Agent spawn: Confirm (AUTH-07)
/// - Default: Allow
pub struct PolicyEngine;

impl Default for PolicyEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl PolicyEngine {
    pub fn new() -> Self {
        Self
    }

    /// Resolve a command string to its authorization policy tier.
    pub fn resolve(&self, command: &str) -> AuthorizationPolicy {
        let cmd_name = command.split_whitespace().next().unwrap_or("");

        // Known builtins: source | . | exec -> SudoOnly; export -> Allow
        match cmd_name {
            "source" | "." | "exec" => return AuthorizationPolicy::SudoOnly,
            "export" => return AuthorizationPolicy::Allow,
            _ => {}
        }

        // Destructive patterns: rm -rf or rm -r -> SudoOnly; rm alone -> Confirm
        if cmd_name == "rm" {
            if command.contains("rm -rf")
                || command.contains("rm -r ")
                || command.ends_with("rm -r")
            {
                return AuthorizationPolicy::SudoOnly;
            }
            return AuthorizationPolicy::Confirm;
        }

        // Network commands: curl | wget -> Confirm
        if cmd_name == "curl" || cmd_name == "wget" {
            return AuthorizationPolicy::Confirm;
        }

        // Agent spawn detection (AUTH-07): path contains /agents/ or first token is "agent"
        if cmd_name == "agent" || command.contains("/agents/") {
            return AuthorizationPolicy::Confirm;
        }

        // Write target detection: scan for redirect operators
        if let Some(target) = extract_write_target(command) {
            if target.starts_with("/tmp/") || target == "/tmp" {
                return AuthorizationPolicy::Allow;
            }
            if target.starts_with("~/") || target.starts_with("/home/") {
                return AuthorizationPolicy::Confirm;
            }
            if target.starts_with("/etc/") || target.starts_with("/usr/") {
                return AuthorizationPolicy::SudoOnly;
            }
            // Other write targets default to Confirm
            return AuthorizationPolicy::Confirm;
        }

        // Default: Allow
        AuthorizationPolicy::Allow
    }
}

/// Extract the write target path from a command containing redirect operators.
///
/// Handles `>`, `>>`, `2>`, `&>` redirections.
fn extract_write_target(command: &str) -> Option<String> {
    // Look for redirect operators: &>, 2>, >>, >
    // Order matters: check multi-char operators first
    let patterns = ["&>", "2>", ">>", ">"];
    for pat in &patterns {
        if let Some(pos) = command.find(pat) {
            let after = &command[pos + pat.len()..];
            let target = after.split_whitespace().next()?;
            if !target.is_empty() {
                return Some(target.to_string());
            }
        }
    }
    None
}

/// Strip the `sudo` prefix keyword from a command.
///
/// Returns (true, rest_of_command) if the command starts with "sudo ",
/// or (true, "") for bare "sudo". Otherwise returns (false, original_command).
pub fn strip_sudo_prefix(command: &str) -> (bool, &str) {
    if command == "sudo" {
        return (true, "");
    }
    if let Some(rest) = command.strip_prefix("sudo ") {
        return (true, rest);
    }
    (false, command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_filesystem_is_allow() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("cat /etc/passwd"),
            AuthorizationPolicy::Allow
        );
        assert_eq!(engine.resolve("ls /home"), AuthorizationPolicy::Allow);
    }

    #[test]
    fn write_tmp_is_allow() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("echo hello > /tmp/out.txt"),
            AuthorizationPolicy::Allow
        );
    }

    #[test]
    fn write_home_is_confirm() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("echo hello > ~/notes.txt"),
            AuthorizationPolicy::Confirm
        );
        assert_eq!(
            engine.resolve("echo hello > /home/user/notes.txt"),
            AuthorizationPolicy::Confirm
        );
    }

    #[test]
    fn rm_rf_is_sudo_only() {
        let engine = PolicyEngine::new();
        assert_eq!(engine.resolve("rm -rf /"), AuthorizationPolicy::SudoOnly);
    }

    #[test]
    fn rm_file_is_confirm() {
        let engine = PolicyEngine::new();
        assert_eq!(engine.resolve("rm file.txt"), AuthorizationPolicy::Confirm);
    }

    #[test]
    fn curl_wget_are_confirm() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("curl https://api.example.com"),
            AuthorizationPolicy::Confirm
        );
        assert_eq!(
            engine.resolve("wget https://example.com"),
            AuthorizationPolicy::Confirm
        );
    }

    #[test]
    fn source_dot_exec_are_sudo_only() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("source script.sh"),
            AuthorizationPolicy::SudoOnly
        );
        assert_eq!(engine.resolve(". script.sh"), AuthorizationPolicy::SudoOnly);
        assert_eq!(engine.resolve("exec bash"), AuthorizationPolicy::SudoOnly);
    }

    #[test]
    fn echo_hello_is_allow() {
        let engine = PolicyEngine::new();
        assert_eq!(engine.resolve("echo hello"), AuthorizationPolicy::Allow);
    }

    #[test]
    fn agent_spawn_is_confirm() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("/usr/lib/agents/bin/some-agent"),
            AuthorizationPolicy::Confirm
        );
        assert_eq!(
            engine.resolve("agent run my-task"),
            AuthorizationPolicy::Confirm
        );
    }

    #[test]
    fn strip_sudo_prefix_with_sudo() {
        assert_eq!(strip_sudo_prefix("sudo rm -rf /"), (true, "rm -rf /"));
    }

    #[test]
    fn strip_sudo_prefix_without_sudo() {
        assert_eq!(strip_sudo_prefix("echo hello"), (false, "echo hello"));
    }

    #[test]
    fn strip_sudo_prefix_bare_sudo() {
        assert_eq!(strip_sudo_prefix("sudo"), (true, ""));
    }

    #[test]
    fn sudoku_is_not_sudo() {
        assert_eq!(strip_sudo_prefix("sudoku"), (false, "sudoku"));
    }

    #[test]
    fn tmp_prefix_edge_cases() {
        let engine = PolicyEngine::new();
        // /tmp/file → Allow
        assert_eq!(
            engine.resolve("echo x > /tmp/file"),
            AuthorizationPolicy::Allow
        );
        // /tmpevil → NOT Allow (must not match /tmp prefix without /)
        assert_ne!(
            engine.resolve("echo x > /tmpevil"),
            AuthorizationPolicy::Allow,
        );
    }

    #[test]
    fn write_to_etc_is_sudo_only() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("echo x > /etc/hosts"),
            AuthorizationPolicy::SudoOnly
        );
    }

    #[test]
    fn write_to_usr_is_sudo_only() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("echo x > /usr/local/bin/script"),
            AuthorizationPolicy::SudoOnly
        );
    }

    #[test]
    fn append_redirect_detected() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("echo x >> ~/log.txt"),
            AuthorizationPolicy::Confirm
        );
    }

    #[test]
    fn rm_r_without_f_is_sudo_only() {
        let engine = PolicyEngine::new();
        assert_eq!(engine.resolve("rm -r dir"), AuthorizationPolicy::SudoOnly);
    }

    #[test]
    fn empty_command_is_allow() {
        let engine = PolicyEngine::new();
        assert_eq!(engine.resolve(""), AuthorizationPolicy::Allow);
    }

    #[test]
    fn write_to_unknown_path_is_confirm() {
        let engine = PolicyEngine::new();
        assert_eq!(
            engine.resolve("echo x > /var/log/app.log"),
            AuthorizationPolicy::Confirm
        );
    }
}
