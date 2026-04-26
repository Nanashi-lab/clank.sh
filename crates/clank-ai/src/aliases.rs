/// Resolve a model alias to its API model ID.
///
/// Short aliases map to API-accepted model identifiers (without snapshot dates).
/// Full model IDs pass through unchanged.
///
/// # Examples
/// ```
/// use clank_ai::aliases::resolve_alias;
/// assert_eq!(resolve_alias("sonnet"), "claude-sonnet-4-6");
/// assert_eq!(resolve_alias("gpt4o"), "gpt-4o");
/// assert_eq!(resolve_alias("claude-sonnet-4-6"), "claude-sonnet-4-6");
/// ```
pub fn resolve_alias(alias_or_id: &str) -> String {
    match alias_or_id {
        "sonnet" => "claude-sonnet-4-6".to_string(),
        "opus" => "claude-opus-4-6".to_string(),
        "haiku" => "claude-haiku-4-5".to_string(),
        "gpt4o" => "gpt-4o".to_string(),
        "gpt4" => "gpt-4-turbo".to_string(),
        _ => alias_or_id.to_string(),
    }
}

/// Determine the provider name for a given full model ID.
///
/// Returns "anthropic" for claude-* models, "openai" for gpt-* models,
/// and "openrouter" as the fallback for other models.
pub fn provider_for_model(model_id: &str) -> &str {
    if model_id.starts_with("claude-") {
        "anthropic"
    } else if model_id.starts_with("gpt-") {
        "openai"
    } else {
        "openrouter"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_sonnet() {
        assert_eq!(resolve_alias("sonnet"), "claude-sonnet-4-6");
    }

    #[test]
    fn resolve_opus() {
        assert_eq!(resolve_alias("opus"), "claude-opus-4-6");
    }

    #[test]
    fn resolve_haiku() {
        assert_eq!(resolve_alias("haiku"), "claude-haiku-4-5");
    }

    #[test]
    fn resolve_gpt4o() {
        assert_eq!(resolve_alias("gpt4o"), "gpt-4o");
    }

    #[test]
    fn resolve_gpt4() {
        assert_eq!(resolve_alias("gpt4"), "gpt-4-turbo");
    }

    #[test]
    fn full_id_passes_through() {
        assert_eq!(resolve_alias("claude-sonnet-4-6"), "claude-sonnet-4-6");
    }

    #[test]
    fn unknown_id_passes_through() {
        assert_eq!(resolve_alias("some-custom-model"), "some-custom-model");
    }

    #[test]
    fn provider_for_claude_model() {
        assert_eq!(provider_for_model("claude-sonnet-4-6"), "anthropic");
        assert_eq!(provider_for_model("claude-opus-4-6"), "anthropic");
    }

    #[test]
    fn provider_for_gpt_model() {
        assert_eq!(provider_for_model("gpt-4o"), "openai");
        assert_eq!(provider_for_model("gpt-4-turbo"), "openai");
    }

    #[test]
    fn provider_for_unknown_model() {
        assert_eq!(provider_for_model("mistral-7b"), "openrouter");
    }
}
