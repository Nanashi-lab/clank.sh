pub mod anthropic;
pub mod openai;
pub mod openrouter;

use crate::http_client::HttpRequest;
use crate::streaming::StreamEvent;
use crate::types::{ApiError, ApiResponse, Message, ToolDefinition};

/// Configuration for an API request.
#[derive(Debug, Clone)]
pub struct RequestConfig {
    pub model: String,
    pub max_tokens: u32,
    pub system: Option<String>,
    pub stream: bool,
}

impl Default for RequestConfig {
    fn default() -> Self {
        Self {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 4096,
            system: None,
            stream: true,
        }
    }
}

/// Information about an available model.
#[derive(Debug, Clone)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub context_window: Option<u32>,
}

/// Provider trait abstracting AI API differences.
///
/// Each provider implementation (Anthropic, OpenAI, OpenRouter) handles
/// its own request format, response parsing, and SSE event format.
/// The rest of the system is provider-agnostic.
pub trait Provider: Send + Sync {
    /// Provider name (e.g., "anthropic", "openai", "openrouter").
    fn name(&self) -> &str;

    /// Build the HTTP request for a messages API call.
    fn build_request(
        &self,
        messages: &[Message],
        tools: &[ToolDefinition],
        config: &RequestConfig,
    ) -> HttpRequest;

    /// Parse a non-streaming response body into an ApiResponse.
    fn parse_response(&self, body: &[u8]) -> Result<ApiResponse, ApiError>;

    /// Parse a single SSE event into a StreamEvent.
    fn parse_sse_event(&self, event_type: &str, data: &str) -> Result<StreamEvent, ApiError>;

    /// List available models for this provider.
    fn available_models(&self) -> Vec<ModelInfo>;

    /// Resolve a model alias to a full model ID for this provider.
    ///
    /// Returns `Some(id)` if this provider handles the model, `None` otherwise.
    fn resolve_model(&self, alias_or_id: &str) -> Option<String>;
}

/// Create a provider instance by name.
///
/// Returns a boxed Provider trait object for the given provider name and API key.
/// Returns `None` if the provider name is not recognized.
pub fn create_provider(name: &str, api_key: &str) -> Option<Box<dyn Provider>> {
    match name {
        "anthropic" => Some(Box::new(anthropic::AnthropicProvider::new(
            api_key.to_string(),
        ))),
        "openai" => Some(Box::new(openai::OpenAiProvider::new(api_key.to_string()))),
        "openrouter" => Some(Box::new(openrouter::OpenRouterProvider::new(
            api_key.to_string(),
        ))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_config_defaults() {
        let config = RequestConfig::default();
        assert_eq!(config.model, "claude-sonnet-4-6");
        assert_eq!(config.max_tokens, 4096);
        assert!(config.system.is_none());
        assert!(config.stream);
    }

    #[test]
    fn model_info_construction() {
        let info = ModelInfo {
            id: "claude-sonnet-4-6".to_string(),
            name: "Claude Sonnet 4.6".to_string(),
            provider: "anthropic".to_string(),
            context_window: Some(200000),
        };
        assert_eq!(info.id, "claude-sonnet-4-6");
        assert_eq!(info.context_window, Some(200000));
    }

    #[test]
    fn create_provider_anthropic() {
        let p = create_provider("anthropic", "key");
        assert!(p.is_some());
        assert_eq!(p.unwrap().name(), "anthropic");
    }

    #[test]
    fn create_provider_openai() {
        let p = create_provider("openai", "key");
        assert!(p.is_some());
        assert_eq!(p.unwrap().name(), "openai");
    }

    #[test]
    fn create_provider_openrouter() {
        let p = create_provider("openrouter", "key");
        assert!(p.is_some());
        assert_eq!(p.unwrap().name(), "openrouter");
    }

    #[test]
    fn create_provider_unknown_returns_none() {
        let p = create_provider("unknown", "key");
        assert!(p.is_none());
    }
}
