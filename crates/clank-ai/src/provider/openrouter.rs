use std::collections::HashMap;

use serde_json::json;

use crate::aliases::resolve_alias;
use crate::http_client::HttpRequest;
use crate::streaming::StreamEvent;
use crate::types::{ApiError, ApiResponse, Message, ToolDefinition};

use super::openai::OpenAiProvider;
use super::{ModelInfo, Provider, RequestConfig};

/// OpenRouter API provider implementation.
///
/// OpenRouter uses an OpenAI-compatible format with additional headers.
/// Delegates parsing to OpenAI helpers since the response format is identical.
pub struct OpenRouterProvider {
    api_key: String,
}

impl OpenRouterProvider {
    /// Create a new OpenRouter provider with the given API key.
    pub fn new(api_key: String) -> Self {
        Self { api_key }
    }
}

impl Provider for OpenRouterProvider {
    fn name(&self) -> &str {
        "openrouter"
    }

    fn build_request(
        &self,
        messages: &[Message],
        tools: &[ToolDefinition],
        config: &RequestConfig,
    ) -> HttpRequest {
        let mut body = json!({
            "model": config.model,
            "max_tokens": config.max_tokens,
            "stream": config.stream,
            "messages": OpenAiProvider::serialize_messages(messages),
        });

        if let Some(ref system) = config.system
            && let Some(arr) = body["messages"].as_array_mut()
        {
            arr.insert(
                0,
                json!({
                    "role": "system",
                    "content": system,
                }),
            );
        }

        if !tools.is_empty() {
            body["tools"] = json!(OpenAiProvider::serialize_tools(tools));
        }

        let mut headers = HashMap::new();
        headers.insert(
            "authorization".to_string(),
            format!("Bearer {}", self.api_key),
        );
        headers.insert("content-type".to_string(), "application/json".to_string());
        headers.insert("x-title".to_string(), "clank-shell".to_string());
        headers.insert("http-referer".to_string(), "https://clank.sh".to_string());

        HttpRequest {
            url: "https://openrouter.ai/api/v1/chat/completions".to_string(),
            method: "POST".to_string(),
            headers,
            body: Some(serde_json::to_vec(&body).unwrap_or_default()),
        }
    }

    fn parse_response(&self, body: &[u8]) -> Result<ApiResponse, ApiError> {
        OpenAiProvider::parse_openai_response(body)
    }

    fn parse_sse_event(&self, _event_type: &str, data: &str) -> Result<StreamEvent, ApiError> {
        OpenAiProvider::parse_openai_sse(data)
    }

    fn available_models(&self) -> Vec<ModelInfo> {
        vec![
            ModelInfo {
                id: "anthropic/claude-sonnet-4-6".to_string(),
                name: "Claude Sonnet 4.6 (via OpenRouter)".to_string(),
                provider: "openrouter".to_string(),
                context_window: Some(200_000),
            },
            ModelInfo {
                id: "openai/gpt-4o".to_string(),
                name: "GPT-4o (via OpenRouter)".to_string(),
                provider: "openrouter".to_string(),
                context_window: Some(128_000),
            },
            ModelInfo {
                id: "google/gemini-2.5-pro".to_string(),
                name: "Gemini 2.5 Pro (via OpenRouter)".to_string(),
                provider: "openrouter".to_string(),
                context_window: Some(1_000_000),
            },
            ModelInfo {
                id: "meta-llama/llama-3-70b-instruct".to_string(),
                name: "Llama 3 70B (via OpenRouter)".to_string(),
                provider: "openrouter".to_string(),
                context_window: Some(8_192),
            },
        ]
    }

    fn resolve_model(&self, alias_or_id: &str) -> Option<String> {
        let resolved = resolve_alias(alias_or_id);
        // OpenRouter accepts both Anthropic and OpenAI model IDs,
        // plus its own prefixed format (provider/model).
        if resolved.contains('/') || resolved.starts_with("claude-") || resolved.starts_with("gpt-")
        {
            Some(resolved)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> OpenRouterProvider {
        OpenRouterProvider::new("or-test-key".to_string())
    }

    #[test]
    fn name_returns_openrouter() {
        assert_eq!(provider().name(), "openrouter");
    }

    #[test]
    fn build_request_sets_url() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.url, "https://openrouter.ai/api/v1/chat/completions");
    }

    #[test]
    fn build_request_sets_authorization_bearer() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.headers["authorization"], "Bearer or-test-key");
    }

    #[test]
    fn build_request_sets_x_title_header() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.headers["x-title"], "clank-shell");
    }

    #[test]
    fn build_request_sets_http_referer_header() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.headers["http-referer"], "https://clank.sh");
    }

    #[test]
    fn build_request_uses_openai_compatible_format() {
        let p = provider();
        let messages = vec![Message::user("hello")];
        let req = p.build_request(&messages, &[], &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[0]["content"], "hello");
    }

    #[test]
    fn build_request_includes_tools_openai_format() {
        let p = provider();
        let tools = vec![ToolDefinition {
            name: "ls".to_string(),
            description: "List files".to_string(),
            input_schema: json!({"type": "object"}),
        }];
        let req = p.build_request(&[], &tools, &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["tools"][0]["type"], "function");
    }

    #[test]
    fn parse_response_delegates_to_openai() {
        let p = provider();
        let body = serde_json::to_vec(&json!({
            "id": "gen-123",
            "model": "anthropic/claude-sonnet-4-6",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Hello!"
                },
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 50, "completion_tokens": 10, "total_tokens": 60}
        }))
        .unwrap();

        let response = p.parse_response(&body).unwrap();
        assert_eq!(response.text_content(), "Hello!");
        assert_eq!(response.stop_reason, "end_turn");
    }

    #[test]
    fn parse_sse_event_delegates_to_openai() {
        let p = provider();
        let event = p.parse_sse_event("data", "[DONE]").unwrap();
        assert_eq!(event, StreamEvent::MessageStop);
    }

    #[test]
    fn available_models_returns_multi_provider_models() {
        let p = provider();
        let models = p.available_models();
        assert!(models.len() >= 3);
        assert!(models.iter().all(|m| m.provider == "openrouter"));
        assert!(models.iter().any(|m| m.id.contains("claude")));
        assert!(models.iter().any(|m| m.id.contains("gpt")));
    }

    #[test]
    fn resolve_model_accepts_anthropic_ids() {
        let p = provider();
        assert_eq!(
            p.resolve_model("sonnet"),
            Some("claude-sonnet-4-6".to_string())
        );
    }

    #[test]
    fn resolve_model_accepts_openai_ids() {
        let p = provider();
        assert_eq!(p.resolve_model("gpt4o"), Some("gpt-4o".to_string()));
    }

    #[test]
    fn resolve_model_accepts_prefixed_ids() {
        let p = provider();
        assert_eq!(
            p.resolve_model("anthropic/claude-sonnet-4-6"),
            Some("anthropic/claude-sonnet-4-6".to_string())
        );
    }

    #[test]
    fn resolve_model_returns_none_for_unknown() {
        let p = provider();
        assert_eq!(p.resolve_model("mistral-7b"), None);
    }
}
