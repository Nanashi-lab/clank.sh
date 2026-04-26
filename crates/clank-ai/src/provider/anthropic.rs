use std::collections::HashMap;

use serde_json::json;

use crate::aliases::resolve_alias;
use crate::http_client::HttpRequest;
use crate::streaming::{self, StreamEvent};
use crate::types::{ApiError, ApiResponse, ContentBlock, Message, ToolDefinition, Usage};

use super::{ModelInfo, Provider, RequestConfig};

/// Anthropic Messages API provider implementation.
///
/// Handles request building, response parsing, and SSE events
/// for the Anthropic Claude API.
pub struct AnthropicProvider {
    api_key: String,
    base_url: String,
}

impl AnthropicProvider {
    /// Create a new Anthropic provider with the given API key.
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            base_url: "https://api.anthropic.com".to_string(),
        }
    }

    /// Create with a custom base URL (for testing or proxies).
    pub fn with_base_url(api_key: String, base_url: String) -> Self {
        Self { api_key, base_url }
    }

    /// Serialize messages to Anthropic JSON format.
    fn serialize_messages(messages: &[Message]) -> serde_json::Value {
        let msgs: Vec<serde_json::Value> = messages
            .iter()
            .map(|msg| {
                let content: Vec<serde_json::Value> = msg
                    .content
                    .iter()
                    .map(|block| match block {
                        ContentBlock::Text { text } => json!({
                            "type": "text",
                            "text": text,
                        }),
                        ContentBlock::ToolUse { id, name, input } => json!({
                            "type": "tool_use",
                            "id": id,
                            "name": name,
                            "input": input,
                        }),
                        ContentBlock::ToolResult {
                            tool_use_id,
                            content,
                            is_error,
                        } => json!({
                            "type": "tool_result",
                            "tool_use_id": tool_use_id,
                            "content": content,
                            "is_error": is_error,
                        }),
                    })
                    .collect();

                json!({
                    "role": msg.role,
                    "content": content,
                })
            })
            .collect();
        serde_json::Value::Array(msgs)
    }

    /// Serialize tool definitions to Anthropic JSON format.
    fn serialize_tools(tools: &[ToolDefinition]) -> serde_json::Value {
        let tool_defs: Vec<serde_json::Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.input_schema,
                })
            })
            .collect();
        serde_json::Value::Array(tool_defs)
    }
}

impl Provider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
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
            "messages": Self::serialize_messages(messages),
        });

        if let Some(ref system) = config.system {
            body["system"] = json!(system);
        }

        if !tools.is_empty() {
            body["tools"] = Self::serialize_tools(tools);
        }

        let mut headers = HashMap::new();
        headers.insert("x-api-key".to_string(), self.api_key.clone());
        headers.insert("anthropic-version".to_string(), "2023-06-01".to_string());
        headers.insert("content-type".to_string(), "application/json".to_string());

        HttpRequest {
            url: format!("{}/v1/messages", self.base_url),
            method: "POST".to_string(),
            headers,
            body: Some(serde_json::to_vec(&body).unwrap_or_default()),
        }
    }

    fn parse_response(&self, body: &[u8]) -> Result<ApiResponse, ApiError> {
        let v: serde_json::Value =
            serde_json::from_slice(body).map_err(|e| ApiError::ParseError(e.to_string()))?;

        // Check for API error response.
        if let Some(error) = v.get("error") {
            let error_type = error["type"].as_str().unwrap_or("unknown");
            let message = error["message"].as_str().unwrap_or("unknown error");
            return Err(match error_type {
                "authentication_error" => ApiError::AuthError(message.to_string()),
                "rate_limit_error" => ApiError::RateLimited {
                    retry_after_secs: 60,
                },
                _ => ApiError::ServerError {
                    status: 500,
                    message: message.to_string(),
                },
            });
        }

        let id = v["id"].as_str().unwrap_or_default().to_string();
        let model = v["model"].as_str().unwrap_or_default().to_string();
        let stop_reason = v["stop_reason"].as_str().unwrap_or("end_turn").to_string();

        let content = v["content"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|block| {
                        let block_type = block["type"].as_str()?;
                        match block_type {
                            "text" => Some(ContentBlock::Text {
                                text: block["text"].as_str().unwrap_or_default().to_string(),
                            }),
                            "tool_use" => Some(ContentBlock::ToolUse {
                                id: block["id"].as_str().unwrap_or_default().to_string(),
                                name: block["name"].as_str().unwrap_or_default().to_string(),
                                input: block["input"].clone(),
                            }),
                            _ => None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        let usage = Usage {
            input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0) as u32,
            output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0) as u32,
        };

        Ok(ApiResponse {
            id,
            model,
            stop_reason,
            content,
            usage,
        })
    }

    fn parse_sse_event(&self, event_type: &str, data: &str) -> Result<StreamEvent, ApiError> {
        streaming::parse_sse_line(event_type, data)
    }

    fn available_models(&self) -> Vec<ModelInfo> {
        vec![
            ModelInfo {
                id: "claude-sonnet-4-6".to_string(),
                name: "Claude Sonnet 4.6".to_string(),
                provider: "anthropic".to_string(),
                context_window: Some(200_000),
            },
            ModelInfo {
                id: "claude-opus-4-6".to_string(),
                name: "Claude Opus 4.6".to_string(),
                provider: "anthropic".to_string(),
                context_window: Some(200_000),
            },
            ModelInfo {
                id: "claude-haiku-4-5".to_string(),
                name: "Claude Haiku 4.5".to_string(),
                provider: "anthropic".to_string(),
                context_window: Some(200_000),
            },
        ]
    }

    fn resolve_model(&self, alias_or_id: &str) -> Option<String> {
        let resolved = resolve_alias(alias_or_id);
        if resolved.starts_with("claude-") {
            Some(resolved)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Role;

    fn provider() -> AnthropicProvider {
        AnthropicProvider::new("test-key".to_string())
    }

    #[test]
    fn name_returns_anthropic() {
        assert_eq!(provider().name(), "anthropic");
    }

    #[test]
    fn build_request_sets_url() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.url, "https://api.anthropic.com/v1/messages");
    }

    #[test]
    fn build_request_sets_headers() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.headers["x-api-key"], "test-key");
        assert_eq!(req.headers["anthropic-version"], "2023-06-01");
        assert_eq!(req.headers["content-type"], "application/json");
    }

    #[test]
    fn build_request_sets_method_post() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.method, "POST");
    }

    #[test]
    fn build_request_includes_model_and_max_tokens() {
        let p = provider();
        let config = RequestConfig {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 8192,
            ..Default::default()
        };
        let req = p.build_request(&[], &[], &config);
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["model"], "claude-sonnet-4-6");
        assert_eq!(body["max_tokens"], 8192);
    }

    #[test]
    fn build_request_sets_stream_true() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["stream"], true);
    }

    #[test]
    fn build_request_includes_system_prompt_when_set() {
        let p = provider();
        let config = RequestConfig {
            system: Some("You are a helpful assistant.".to_string()),
            ..Default::default()
        };
        let req = p.build_request(&[], &[], &config);
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["system"], "You are a helpful assistant.");
    }

    #[test]
    fn build_request_excludes_system_when_none() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert!(body.get("system").is_none());
    }

    #[test]
    fn build_request_includes_tools_when_provided() {
        let p = provider();
        let tools = vec![ToolDefinition {
            name: "ls".to_string(),
            description: "List files".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                }
            }),
        }];
        let req = p.build_request(&[], &tools, &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        let tools_arr = body["tools"].as_array().unwrap();
        assert_eq!(tools_arr.len(), 1);
        assert_eq!(tools_arr[0]["name"], "ls");
    }

    #[test]
    fn build_request_excludes_tools_when_empty() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert!(body.get("tools").is_none());
    }

    #[test]
    fn build_request_serializes_messages() {
        let p = provider();
        let messages = vec![
            Message::user("What files are here?"),
            Message {
                role: Role::Assistant,
                content: vec![
                    ContentBlock::Text {
                        text: "Let me check".to_string(),
                    },
                    ContentBlock::ToolUse {
                        id: "toolu_1".to_string(),
                        name: "ls".to_string(),
                        input: json!({"path": "."}),
                    },
                ],
            },
            Message {
                role: Role::User,
                content: vec![ContentBlock::ToolResult {
                    tool_use_id: "toolu_1".to_string(),
                    content: "file.txt\nCargo.toml".to_string(),
                    is_error: false,
                }],
            },
        ];
        let req = p.build_request(&messages, &[], &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[1]["role"], "assistant");
        assert_eq!(msgs[1]["content"][1]["type"], "tool_use");
        assert_eq!(msgs[2]["content"][0]["type"], "tool_result");
    }

    #[test]
    fn parse_response_text() {
        let p = provider();
        let body = serde_json::to_vec(&json!({
            "id": "msg_123",
            "type": "message",
            "role": "assistant",
            "model": "claude-sonnet-4-6",
            "stop_reason": "end_turn",
            "content": [
                {"type": "text", "text": "Hello, world!"}
            ],
            "usage": {"input_tokens": 100, "output_tokens": 20}
        }))
        .unwrap();

        let response = p.parse_response(&body).unwrap();
        assert_eq!(response.id, "msg_123");
        assert_eq!(response.model, "claude-sonnet-4-6");
        assert_eq!(response.stop_reason, "end_turn");
        assert_eq!(response.text_content(), "Hello, world!");
        assert_eq!(response.usage.input_tokens, 100);
        assert_eq!(response.usage.output_tokens, 20);
    }

    #[test]
    fn parse_response_tool_use() {
        let p = provider();
        let body = serde_json::to_vec(&json!({
            "id": "msg_456",
            "model": "claude-sonnet-4-6",
            "stop_reason": "tool_use",
            "content": [
                {"type": "text", "text": "Let me check."},
                {
                    "type": "tool_use",
                    "id": "toolu_abc",
                    "name": "ls",
                    "input": {"path": "."}
                }
            ],
            "usage": {"input_tokens": 200, "output_tokens": 50}
        }))
        .unwrap();

        let response = p.parse_response(&body).unwrap();
        assert_eq!(response.stop_reason, "tool_use");
        assert_eq!(response.tool_uses().len(), 1);
        assert_eq!(response.text_content(), "Let me check.");
    }

    #[test]
    fn parse_response_auth_error() {
        let p = provider();
        let body = serde_json::to_vec(&json!({
            "type": "error",
            "error": {
                "type": "authentication_error",
                "message": "invalid x-api-key"
            }
        }))
        .unwrap();

        let result = p.parse_response(&body);
        assert!(matches!(result, Err(ApiError::AuthError(_))));
    }

    #[test]
    fn parse_response_rate_limit_error() {
        let p = provider();
        let body = serde_json::to_vec(&json!({
            "type": "error",
            "error": {
                "type": "rate_limit_error",
                "message": "Rate limited"
            }
        }))
        .unwrap();

        let result = p.parse_response(&body);
        assert!(matches!(result, Err(ApiError::RateLimited { .. })));
    }

    #[test]
    fn parse_sse_event_delegates_to_streaming() {
        let p = provider();
        let data = r#"{"type":"message_stop"}"#;
        let event = p.parse_sse_event("message_stop", data).unwrap();
        assert_eq!(event, crate::streaming::StreamEvent::MessageStop);
    }

    #[test]
    fn available_models_returns_three() {
        let p = provider();
        let models = p.available_models();
        assert_eq!(models.len(), 3);
        assert!(models.iter().any(|m| m.id.contains("sonnet")));
        assert!(models.iter().any(|m| m.id.contains("opus")));
        assert!(models.iter().any(|m| m.id.contains("haiku")));
    }

    #[test]
    fn resolve_model_resolves_aliases() {
        let p = provider();
        assert_eq!(
            p.resolve_model("sonnet"),
            Some("claude-sonnet-4-6".to_string())
        );
        assert_eq!(p.resolve_model("opus"), Some("claude-opus-4-6".to_string()));
        assert_eq!(
            p.resolve_model("haiku"),
            Some("claude-haiku-4-5".to_string())
        );
    }

    #[test]
    fn resolve_model_passes_through_full_claude_ids() {
        let p = provider();
        assert_eq!(
            p.resolve_model("claude-sonnet-4-6"),
            Some("claude-sonnet-4-6".to_string())
        );
    }

    #[test]
    fn resolve_model_returns_none_for_non_claude() {
        let p = provider();
        assert_eq!(p.resolve_model("gpt-4o"), None);
        assert_eq!(p.resolve_model("gpt4o"), None);
    }

    #[test]
    fn custom_base_url() {
        let p = AnthropicProvider::with_base_url(
            "key".to_string(),
            "http://localhost:8080".to_string(),
        );
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.url, "http://localhost:8080/v1/messages");
    }
}
