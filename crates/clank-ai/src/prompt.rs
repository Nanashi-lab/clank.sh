use crate::types::ToolDefinition;

/// Generate the AI system prompt.
///
/// Includes identity section per locked decisions:
/// - Identity: "You are clank shell..."
/// - Constraints: cannot sudo, confirmation-required commands pause
/// - Tool count summary
///
/// Does NOT include baked-in shell state, VFS layout, or environment.
/// The AI discovers those via tools.
pub fn generate_system_prompt(_tools: &[ToolDefinition]) -> String {
    "You are clank, an AI-integrated Unix shell. \
     You run commands using the execute tool. \
     You cannot sudo. \
     Confirmation-required commands will pause for user approval."
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_includes_identity() {
        let prompt = generate_system_prompt(&[]);
        assert!(prompt.contains("You are clank"));
    }

    #[test]
    fn prompt_includes_no_sudo() {
        let prompt = generate_system_prompt(&[]);
        assert!(prompt.contains("You cannot sudo"));
    }

    #[test]
    fn prompt_includes_confirmation_instruction() {
        let prompt = generate_system_prompt(&[]);
        assert!(prompt.contains("Confirmation-required commands will pause for user approval"));
    }

    #[test]
    fn prompt_mentions_execute() {
        let prompt = generate_system_prompt(&[]);
        assert!(prompt.contains("execute tool"));
    }

    #[test]
    fn prompt_does_not_include_vfs_layout() {
        let prompt = generate_system_prompt(&[]);
        assert!(!prompt.contains("VFS Layout"));
        assert!(!prompt.contains("/proc/"));
    }

    #[test]
    fn prompt_does_not_include_environment() {
        let prompt = generate_system_prompt(&[]);
        assert!(!prompt.contains("HOME="));
        assert!(!prompt.contains("PATH="));
    }
}
