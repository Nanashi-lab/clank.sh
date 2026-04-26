use crate::types::ApiError;
use serde_json::Value;

/// The type of content in a content block.
#[derive(Debug, Clone, PartialEq)]
pub enum ContentType {
    Text,
    ToolUse { id: String, name: String },
}

/// A delta update within a content block.
#[derive(Debug, Clone, PartialEq)]
pub enum Delta {
    TextDelta { text: String },
    InputJsonDelta { partial_json: String },
}

/// An SSE event from the Anthropic streaming API.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    MessageStart {
        message_id: String,
        model: String,
        input_tokens: u32,
    },
    ContentBlockStart {
        index: usize,
        content_type: ContentType,
    },
    ContentBlockDelta {
        index: usize,
        delta: Delta,
    },
    ContentBlockStop {
        index: usize,
    },
    MessageDelta {
        stop_reason: String,
        output_tokens: u32,
    },
    MessageStop,
    Ping,
    Error {
        error_type: String,
        message: String,
    },
}

/// Parse a single SSE event from its event type and JSON data payload.
///
/// The `event_type` corresponds to the SSE `event:` field (e.g. "message_start").
/// The `data` is the JSON string from the SSE `data:` field.
pub fn parse_sse_line(event_type: &str, data: &str) -> Result<StreamEvent, ApiError> {
    match event_type {
        "message_start" => {
            let v: Value =
                serde_json::from_str(data).map_err(|e| ApiError::ParseError(e.to_string()))?;
            let message = &v["message"];
            Ok(StreamEvent::MessageStart {
                message_id: message["id"].as_str().unwrap_or_default().to_string(),
                model: message["model"].as_str().unwrap_or_default().to_string(),
                input_tokens: message["usage"]["input_tokens"].as_u64().unwrap_or(0) as u32,
            })
        }
        "content_block_start" => {
            let v: Value =
                serde_json::from_str(data).map_err(|e| ApiError::ParseError(e.to_string()))?;
            let index = v["index"].as_u64().unwrap_or(0) as usize;
            let block = &v["content_block"];
            let block_type = block["type"].as_str().unwrap_or("text");
            let content_type = match block_type {
                "tool_use" => ContentType::ToolUse {
                    id: block["id"].as_str().unwrap_or_default().to_string(),
                    name: block["name"].as_str().unwrap_or_default().to_string(),
                },
                _ => ContentType::Text,
            };
            Ok(StreamEvent::ContentBlockStart {
                index,
                content_type,
            })
        }
        "content_block_delta" => {
            let v: Value =
                serde_json::from_str(data).map_err(|e| ApiError::ParseError(e.to_string()))?;
            let index = v["index"].as_u64().unwrap_or(0) as usize;
            let delta_obj = &v["delta"];
            let delta_type = delta_obj["type"].as_str().unwrap_or("");
            let delta = match delta_type {
                "text_delta" => Delta::TextDelta {
                    text: delta_obj["text"].as_str().unwrap_or_default().to_string(),
                },
                "input_json_delta" => Delta::InputJsonDelta {
                    partial_json: delta_obj["partial_json"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                },
                other => {
                    return Err(ApiError::ParseError(format!("unknown delta type: {other}")));
                }
            };
            Ok(StreamEvent::ContentBlockDelta { index, delta })
        }
        "content_block_stop" => {
            let v: Value =
                serde_json::from_str(data).map_err(|e| ApiError::ParseError(e.to_string()))?;
            let index = v["index"].as_u64().unwrap_or(0) as usize;
            Ok(StreamEvent::ContentBlockStop { index })
        }
        "message_delta" => {
            let v: Value =
                serde_json::from_str(data).map_err(|e| ApiError::ParseError(e.to_string()))?;
            Ok(StreamEvent::MessageDelta {
                stop_reason: v["delta"]["stop_reason"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0) as u32,
            })
        }
        "message_stop" => Ok(StreamEvent::MessageStop),
        "ping" => Ok(StreamEvent::Ping),
        "error" => {
            let v: Value =
                serde_json::from_str(data).map_err(|e| ApiError::ParseError(e.to_string()))?;
            Ok(StreamEvent::Error {
                error_type: v["error"]["type"].as_str().unwrap_or_default().to_string(),
                message: v["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            })
        }
        other => Err(ApiError::ParseError(format!("unknown event type: {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_message_start() {
        let data = r#"{"type":"message_start","message":{"id":"msg_123","type":"message","role":"assistant","content":[],"model":"claude-sonnet-4-6","stop_reason":null,"usage":{"input_tokens":500,"output_tokens":1}}}"#;
        let event = parse_sse_line("message_start", data).unwrap();
        assert_eq!(
            event,
            StreamEvent::MessageStart {
                message_id: "msg_123".to_string(),
                model: "claude-sonnet-4-6".to_string(),
                input_tokens: 500,
            }
        );
    }

    #[test]
    fn parse_content_block_start_text() {
        let data =
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#;
        let event = parse_sse_line("content_block_start", data).unwrap();
        assert_eq!(
            event,
            StreamEvent::ContentBlockStart {
                index: 0,
                content_type: ContentType::Text,
            }
        );
    }

    #[test]
    fn parse_content_block_start_tool_use() {
        let data = r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_xxx","name":"ls","input":{}}}"#;
        let event = parse_sse_line("content_block_start", data).unwrap();
        assert_eq!(
            event,
            StreamEvent::ContentBlockStart {
                index: 1,
                content_type: ContentType::ToolUse {
                    id: "toolu_xxx".to_string(),
                    name: "ls".to_string(),
                },
            }
        );
    }

    #[test]
    fn parse_content_block_delta_text() {
        let data = r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Let me check"}}"#;
        let event = parse_sse_line("content_block_delta", data).unwrap();
        assert_eq!(
            event,
            StreamEvent::ContentBlockDelta {
                index: 0,
                delta: Delta::TextDelta {
                    text: "Let me check".to_string(),
                },
            }
        );
    }

    #[test]
    fn parse_content_block_delta_input_json() {
        let data = r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\": \".\"}"}}"#;
        let event = parse_sse_line("content_block_delta", data).unwrap();
        assert_eq!(
            event,
            StreamEvent::ContentBlockDelta {
                index: 1,
                delta: Delta::InputJsonDelta {
                    partial_json: r#"{"path": "."}"#.to_string(),
                },
            }
        );
    }

    #[test]
    fn parse_content_block_stop() {
        let data = r#"{"type":"content_block_stop","index":0}"#;
        let event = parse_sse_line("content_block_stop", data).unwrap();
        assert_eq!(event, StreamEvent::ContentBlockStop { index: 0 });
    }

    #[test]
    fn parse_message_delta() {
        let data = r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":50}}"#;
        let event = parse_sse_line("message_delta", data).unwrap();
        assert_eq!(
            event,
            StreamEvent::MessageDelta {
                stop_reason: "tool_use".to_string(),
                output_tokens: 50,
            }
        );
    }

    #[test]
    fn parse_message_stop() {
        let event = parse_sse_line("message_stop", r#"{"type":"message_stop"}"#).unwrap();
        assert_eq!(event, StreamEvent::MessageStop);
    }

    #[test]
    fn parse_ping() {
        let event = parse_sse_line("ping", r#"{"type":"ping"}"#).unwrap();
        assert_eq!(event, StreamEvent::Ping);
    }

    #[test]
    fn parse_error_event() {
        let data = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
        let event = parse_sse_line("error", data).unwrap();
        assert_eq!(
            event,
            StreamEvent::Error {
                error_type: "overloaded_error".to_string(),
                message: "Overloaded".to_string(),
            }
        );
    }

    #[test]
    fn parse_unknown_event_type_errors() {
        let result = parse_sse_line("unknown_event", "{}");
        assert!(result.is_err());
    }

    #[test]
    fn parse_invalid_json_errors() {
        let result = parse_sse_line("message_start", "not json");
        assert!(result.is_err());
    }
}
