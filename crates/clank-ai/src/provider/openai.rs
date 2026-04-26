use std::collections::HashMap;

use serde_json::json;

use crate::aliases::resolve_alias;
use crate::http_client::HttpRequest;
use crate::streaming::StreamEvent;
use crate::types::{ApiError, ApiResponse, ContentBlock, Message, ToolDefinition, Usage};

use super::{ModelInfo, Provider, RequestConfig};

/// OpenAI Chat Completions API provider implementation.
///
/// Handles request building, response parsing, and SSE events
/// for the OpenAI API (gpt-4o, gpt-4-turbo, etc.).
pub struct OpenAiProvider {
    api_key: String,
    base_url: String,
}

impl OpenAiProvider {
    /// Create a new OpenAI provider with the given API key.
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            base_url: "https://api.openai.com/v1".to_string(),
        }
    }

    /// Create with a custom base URL (for testing or proxies).
    pub fn with_base_url(api_key: String, base_url: String) -> Self {
        Self { api_key, base_url }
    }

    /// Serialize messages to OpenAI format.
    pub(crate) fn serialize_messages(messages: &[Message]) -> Vec<serde_json::Value> {
        messages
            .iter()
            .flat_map(|msg| {
                // OpenAI uses a different format for tool results: each tool result
                // is a separate message with role "tool".
                let role_str = msg.role.to_string();

                // Check if this message has tool results mixed with other content.
                let has_tool_results = msg
                    .content
                    .iter()
                    .any(|b| matches!(b, ContentBlock::ToolResult { .. }));

                if has_tool_results {
                    // Each tool result becomes its own message.
                    msg.content
                        .iter()
                        .filter_map(|block| match block {
                            ContentBlock::ToolResult {
                                tool_use_id,
                                content,
                                ..
                            } => Some(json!({
                                "role": "tool",
                                "tool_call_id": tool_use_id,
                                "content": content,
                            })),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                } else {
                    // Build a single message.
                    let has_tool_use = msg
                        .content
                        .iter()
                        .any(|b| matches!(b, ContentBlock::ToolUse { .. }));

                    if has_tool_use {
                        // Assistant message with tool calls.
                        let text_content: String = msg
                            .content
                            .iter()
                            .filter_map(|b| match b {
                                ContentBlock::Text { text } => Some(text.as_str()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join("");

                        let tool_calls: Vec<serde_json::Value> = msg
                            .content
                            .iter()
                            .filter_map(|b| match b {
                                ContentBlock::ToolUse { id, name, input } => Some(json!({
                                    "id": id,
                                    "type": "function",
                                    "function": {
                                        "name": name,
                                        "arguments": input.to_string(),
                                    }
                                })),
                                _ => None,
                            })
                            .collect();

                        let mut msg_json = json!({
                            "role": role_str,
                            "tool_calls": tool_calls,
                        });
                        if !text_content.is_empty() {
                            msg_json["content"] = json!(text_content);
                        }
                        vec![msg_json]
                    } else {
                        // Simple text message.
                        let text: String = msg
                            .content
                            .iter()
                            .filter_map(|b| match b {
                                ContentBlock::Text { text } => Some(text.as_str()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join("");

                        vec![json!({
                            "role": role_str,
                            "content": text,
                        })]
                    }
                }
            })
            .collect()
    }

    /// Serialize tool definitions to OpenAI format.
    pub(crate) fn serialize_tools(tools: &[ToolDefinition]) -> Vec<serde_json::Value> {
        tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.input_schema,
                    }
                })
            })
            .collect()
    }

    /// Parse an OpenAI response body into an ApiResponse.
    pub(crate) fn parse_openai_response(body: &[u8]) -> Result<ApiResponse, ApiError> {
        let v: serde_json::Value =
            serde_json::from_slice(body).map_err(|e| ApiError::ParseError(e.to_string()))?;

        // Check for error response.
        if let Some(error) = v.get("error") {
            let error_type = error["type"].as_str().unwrap_or("unknown");
            let message = error["message"].as_str().unwrap_or("unknown error");
            return Err(match error_type {
                "authentication_error" | "invalid_api_key" => {
                    ApiError::AuthError(message.to_string())
                }
                "rate_limit_error" | "rate_limit_exceeded" => ApiError::RateLimited {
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

        let choice = &v["choices"][0];
        let finish_reason = choice["finish_reason"]
            .as_str()
            .unwrap_or("stop")
            .to_string();

        // Map OpenAI finish_reason to our stop_reason format.
        let stop_reason = match finish_reason.as_str() {
            "stop" => "end_turn".to_string(),
            "tool_calls" => "tool_use".to_string(),
            other => other.to_string(),
        };

        let message = &choice["message"];
        let mut content = Vec::new();

        // Extract text content.
        if let Some(text) = message["content"].as_str()
            && !text.is_empty()
        {
            content.push(ContentBlock::Text {
                text: text.to_string(),
            });
        }

        // Extract tool calls.
        if let Some(tool_calls) = message["tool_calls"].as_array() {
            for tc in tool_calls {
                let id = tc["id"].as_str().unwrap_or_default().to_string();
                let name = tc["function"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let arguments_str = tc["function"]["arguments"].as_str().unwrap_or("{}");
                let input: serde_json::Value =
                    serde_json::from_str(arguments_str).unwrap_or(json!({}));
                content.push(ContentBlock::ToolUse { id, name, input });
            }
        }

        let usage = Usage {
            input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32,
            output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32,
        };

        Ok(ApiResponse {
            id,
            model,
            stop_reason,
            content,
            usage,
        })
    }

    /// Parse an OpenAI SSE event into a StreamEvent.
    ///
    /// OpenAI SSE format: `data: {...}` with `data: [DONE]` as terminator.
    /// The delta is in `choices[0].delta`.
    pub(crate) fn parse_openai_sse(data: &str) -> Result<StreamEvent, ApiError> {
        // OpenAI uses [DONE] as stream terminator.
        if data.trim() == "[DONE]" {
            return Ok(StreamEvent::MessageStop);
        }

        let v: serde_json::Value =
            serde_json::from_str(data).map_err(|e| ApiError::ParseError(e.to_string()))?;

        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        let finish_reason = choice["finish_reason"].as_str();

        // If there is a finish_reason, emit MessageDelta.
        if let Some(reason) = finish_reason {
            let stop_reason = match reason {
                "stop" => "end_turn",
                "tool_calls" => "tool_use",
                other => other,
            };
            return Ok(StreamEvent::MessageDelta {
                stop_reason: stop_reason.to_string(),
                output_tokens: v["usage"]
                    .get("completion_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
            });
        }

        // Text delta.
        if let Some(text) = delta["content"].as_str() {
            return Ok(StreamEvent::ContentBlockDelta {
                index: 0,
                delta: crate::streaming::Delta::TextDelta {
                    text: text.to_string(),
                },
            });
        }

        // Tool call delta.
        if let Some(tool_calls) = delta["tool_calls"].as_array()
            && let Some(tc) = tool_calls.first()
        {
            let index = tc["index"].as_u64().unwrap_or(0) as usize;

            // If function name is present, this is a new tool call start.
            if let Some(name) = tc["function"]["name"].as_str() {
                let id = tc["id"].as_str().unwrap_or_default().to_string();
                return Ok(StreamEvent::ContentBlockStart {
                    index,
                    content_type: crate::streaming::ContentType::ToolUse {
                        id,
                        name: name.to_string(),
                    },
                });
            }

            // Otherwise it's arguments streaming.
            if let Some(args) = tc["function"]["arguments"].as_str() {
                return Ok(StreamEvent::ContentBlockDelta {
                    index,
                    delta: crate::streaming::Delta::InputJsonDelta {
                        partial_json: args.to_string(),
                    },
                });
            }
        }

        // Role-only delta (first chunk) or empty -- treat as ping.
        Ok(StreamEvent::Ping)
    }
}

impl Provider for OpenAiProvider {
    fn name(&self) -> &str {
        "openai"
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
            // OpenAI uses a system message at the beginning.
            if let Some(arr) = body["messages"].as_array_mut() {
                arr.insert(
                    0,
                    json!({
                        "role": "system",
                        "content": system,
                    }),
                );
            }
        }

        if !tools.is_empty() {
            body["tools"] = json!(Self::serialize_tools(tools));
        }

        let mut headers = HashMap::new();
        headers.insert(
            "authorization".to_string(),
            format!("Bearer {}", self.api_key),
        );
        headers.insert("content-type".to_string(), "application/json".to_string());

        HttpRequest {
            url: format!("{}/chat/completions", self.base_url),
            method: "POST".to_string(),
            headers,
            body: Some(serde_json::to_vec(&body).unwrap_or_default()),
        }
    }

    fn parse_response(&self, body: &[u8]) -> Result<ApiResponse, ApiError> {
        Self::parse_openai_response(body)
    }

    fn parse_sse_event(&self, _event_type: &str, data: &str) -> Result<StreamEvent, ApiError> {
        Self::parse_openai_sse(data)
    }

    fn available_models(&self) -> Vec<ModelInfo> {
        vec![
            ModelInfo {
                id: "gpt-4o".to_string(),
                name: "GPT-4o".to_string(),
                provider: "openai".to_string(),
                context_window: Some(128_000),
            },
            ModelInfo {
                id: "gpt-4-turbo".to_string(),
                name: "GPT-4 Turbo".to_string(),
                provider: "openai".to_string(),
                context_window: Some(128_000),
            },
        ]
    }

    fn resolve_model(&self, alias_or_id: &str) -> Option<String> {
        let resolved = resolve_alias(alias_or_id);
        if resolved.starts_with("gpt-") {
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

    fn provider() -> OpenAiProvider {
        OpenAiProvider::new("test-key".to_string())
    }

    #[test]
    fn name_returns_openai() {
        assert_eq!(provider().name(), "openai");
    }

    #[test]
    fn build_request_sets_url() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.url, "https://api.openai.com/v1/chat/completions");
    }

    #[test]
    fn build_request_sets_authorization_bearer() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.headers["authorization"], "Bearer test-key");
    }

    #[test]
    fn build_request_sets_content_type() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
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
            model: "gpt-4o".to_string(),
            max_tokens: 4096,
            ..Default::default()
        };
        let req = p.build_request(&[], &[], &config);
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["model"], "gpt-4o");
        assert_eq!(body["max_tokens"], 4096);
    }

    #[test]
    fn build_request_sets_stream() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["stream"], true);
    }

    #[test]
    fn build_request_includes_system_as_message() {
        let p = provider();
        let config = RequestConfig {
            system: Some("You are a helpful assistant.".to_string()),
            ..Default::default()
        };
        let req = p.build_request(&[], &[], &config);
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], "You are a helpful assistant.");
    }

    #[test]
    fn build_request_serializes_messages_openai_format() {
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
                        id: "call_1".to_string(),
                        name: "ls".to_string(),
                        input: json!({"path": "."}),
                    },
                ],
            },
            Message {
                role: Role::User,
                content: vec![ContentBlock::ToolResult {
                    tool_use_id: "call_1".to_string(),
                    content: "file.txt\nCargo.toml".to_string(),
                    is_error: false,
                }],
            },
        ];
        let req = p.build_request(&messages, &[], &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        // First: user text message
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[0]["content"], "What files are here?");
        // Second: assistant with tool_calls
        assert_eq!(msgs[1]["role"], "assistant");
        assert!(msgs[1]["tool_calls"].is_array());
        assert_eq!(msgs[1]["tool_calls"][0]["function"]["name"], "ls");
        // Third: tool result
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "call_1");
    }

    #[test]
    fn build_request_includes_tools_openai_format() {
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
        assert_eq!(tools_arr[0]["type"], "function");
        assert_eq!(tools_arr[0]["function"]["name"], "ls");
        assert_eq!(tools_arr[0]["function"]["description"], "List files");
    }

    #[test]
    fn build_request_excludes_tools_when_empty() {
        let p = provider();
        let req = p.build_request(&[], &[], &RequestConfig::default());
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        assert!(body.get("tools").is_none());
    }

    #[test]
    fn parse_response_text() {
        let p = provider();
        let body = serde_json::to_vec(&json!({
            "id": "chatcmpl-123",
            "object": "chat.completion",
            "model": "gpt-4o",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Hello, world!"
                },
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 100, "completion_tokens": 20, "total_tokens": 120}
        }))
        .unwrap();

        let response = p.parse_response(&body).unwrap();
        assert_eq!(response.id, "chatcmpl-123");
        assert_eq!(response.model, "gpt-4o");
        assert_eq!(response.stop_reason, "end_turn");
        assert_eq!(response.text_content(), "Hello, world!");
        assert_eq!(response.usage.input_tokens, 100);
        assert_eq!(response.usage.output_tokens, 20);
    }

    #[test]
    fn parse_response_tool_calls() {
        let p = provider();
        let body = serde_json::to_vec(&json!({
            "id": "chatcmpl-456",
            "model": "gpt-4o",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Let me check.",
                    "tool_calls": [{
                        "id": "call_abc",
                        "type": "function",
                        "function": {
                            "name": "ls",
                            "arguments": "{\"path\":\".\"}"
                        }
                    }]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {"prompt_tokens": 200, "completion_tokens": 50, "total_tokens": 250}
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
            "error": {
                "type": "invalid_api_key",
                "message": "Incorrect API key provided"
            }
        }))
        .unwrap();

        let result = p.parse_response(&body);
        assert!(matches!(result, Err(ApiError::AuthError(_))));
    }

    #[test]
    fn parse_sse_event_text_delta() {
        let p = provider();
        let data = r#"{"id":"chatcmpl-x","choices":[{"index":0,"delta":{"content":"Hello"},"finish_reason":null}]}"#;
        let event = p.parse_sse_event("data", data).unwrap();
        assert!(matches!(
            event,
            StreamEvent::ContentBlockDelta {
                index: 0,
                delta: crate::streaming::Delta::TextDelta { .. },
            }
        ));
    }

    #[test]
    fn parse_sse_event_done() {
        let p = provider();
        let event = p.parse_sse_event("data", "[DONE]").unwrap();
        assert_eq!(event, StreamEvent::MessageStop);
    }

    #[test]
    fn parse_sse_event_finish_reason() {
        let p = provider();
        let data =
            r#"{"id":"chatcmpl-x","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#;
        let event = p.parse_sse_event("data", data).unwrap();
        assert!(matches!(event, StreamEvent::MessageDelta { .. }));
    }

    #[test]
    fn parse_sse_event_tool_call_start() {
        let p = provider();
        let data = r#"{"id":"chatcmpl-x","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"ls","arguments":""}}]},"finish_reason":null}]}"#;
        let event = p.parse_sse_event("data", data).unwrap();
        assert!(matches!(
            event,
            StreamEvent::ContentBlockStart {
                index: 0,
                content_type: crate::streaming::ContentType::ToolUse { .. },
            }
        ));
    }

    #[test]
    fn parse_sse_event_tool_call_args() {
        let p = provider();
        let data = r#"{"id":"chatcmpl-x","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"path\":"}}]},"finish_reason":null}]}"#;
        let event = p.parse_sse_event("data", data).unwrap();
        assert!(matches!(
            event,
            StreamEvent::ContentBlockDelta {
                index: 0,
                delta: crate::streaming::Delta::InputJsonDelta { .. },
            }
        ));
    }

    #[test]
    fn available_models_returns_gpt4o_and_turbo() {
        let p = provider();
        let models = p.available_models();
        assert_eq!(models.len(), 2);
        assert!(models.iter().any(|m| m.id == "gpt-4o"));
        assert!(models.iter().any(|m| m.id == "gpt-4-turbo"));
    }

    #[test]
    fn resolve_model_resolves_gpt_aliases() {
        let p = provider();
        assert_eq!(p.resolve_model("gpt4o"), Some("gpt-4o".to_string()));
        assert_eq!(p.resolve_model("gpt4"), Some("gpt-4-turbo".to_string()));
    }

    #[test]
    fn resolve_model_passes_through_full_gpt_ids() {
        let p = provider();
        assert_eq!(p.resolve_model("gpt-4o"), Some("gpt-4o".to_string()));
        assert_eq!(
            p.resolve_model("gpt-4-turbo"),
            Some("gpt-4-turbo".to_string())
        );
    }

    #[test]
    fn resolve_model_returns_none_for_non_gpt() {
        let p = provider();
        assert_eq!(p.resolve_model("claude-sonnet-4-6"), None);
        assert_eq!(p.resolve_model("sonnet"), None);
    }

    #[test]
    fn custom_base_url() {
        let p =
            OpenAiProvider::with_base_url("key".to_string(), "http://localhost:8080".to_string());
        let req = p.build_request(&[], &[], &RequestConfig::default());
        assert_eq!(req.url, "http://localhost:8080/chat/completions");
    }
}
