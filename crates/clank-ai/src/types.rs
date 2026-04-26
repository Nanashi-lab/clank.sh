use serde::{Deserialize, Serialize};
use std::fmt;

/// Role in a conversation message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Role::User => write!(f, "user"),
            Role::Assistant => write!(f, "assistant"),
        }
    }
}

/// A single content block within a message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        #[serde(default)]
        is_error: bool,
    },
}

/// A conversation message with role and content blocks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

impl Message {
    /// Create a user message with a single text block.
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: vec![ContentBlock::Text { text: text.into() }],
        }
    }

    /// Create an assistant message with a single text block.
    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: vec![ContentBlock::Text { text: text.into() }],
        }
    }
}

/// Definition of a tool the AI can invoke.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

/// Token usage statistics from the API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u32,
    pub output_tokens: u32,
}

/// A complete API response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiResponse {
    pub id: String,
    pub model: String,
    pub stop_reason: String,
    pub content: Vec<ContentBlock>,
    pub usage: Usage,
}

impl ApiResponse {
    /// Extract all text content concatenated together.
    pub fn text_content(&self) -> String {
        self.content
            .iter()
            .filter_map(|block| match block {
                ContentBlock::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("")
    }

    /// Get references to all tool_use content blocks.
    pub fn tool_uses(&self) -> Vec<&ContentBlock> {
        self.content
            .iter()
            .filter(|block| matches!(block, ContentBlock::ToolUse { .. }))
            .collect()
    }

    /// Convert this response into an assistant message.
    pub fn as_assistant_message(&self) -> Message {
        Message {
            role: Role::Assistant,
            content: self.content.clone(),
        }
    }
}

/// Errors from AI API operations.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("HTTP error: {status} {message}")]
    HttpError { status: u16, message: String },

    #[error("Parse error: {0}")]
    ParseError(String),

    #[error("Stream error: {0}")]
    StreamError(String),

    #[error("Authentication error: {0}")]
    AuthError(String),

    #[error("Rate limited: retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: u64 },

    #[error("Server error: {status} {message}")]
    ServerError { status: u16, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_user_creates_text_block() {
        let msg = Message::user("hello");
        assert_eq!(msg.role, Role::User);
        assert_eq!(msg.content.len(), 1);
        assert!(matches!(&msg.content[0], ContentBlock::Text { text } if text == "hello"));
    }

    #[test]
    fn message_assistant_creates_text_block() {
        let msg = Message::assistant("hi there");
        assert_eq!(msg.role, Role::Assistant);
        assert!(matches!(&msg.content[0], ContentBlock::Text { text } if text == "hi there"));
    }

    #[test]
    fn content_block_text_variant() {
        let block = ContentBlock::Text {
            text: "test".to_string(),
        };
        assert!(matches!(block, ContentBlock::Text { .. }));
    }

    #[test]
    fn content_block_tool_use_variant() {
        let block = ContentBlock::ToolUse {
            id: "toolu_123".to_string(),
            name: "ls".to_string(),
            input: serde_json::json!({"path": "."}),
        };
        assert!(matches!(block, ContentBlock::ToolUse { .. }));
    }

    #[test]
    fn content_block_tool_result_variant() {
        let block = ContentBlock::ToolResult {
            tool_use_id: "toolu_123".to_string(),
            content: "file1.txt\nfile2.rs".to_string(),
            is_error: false,
        };
        assert!(matches!(block, ContentBlock::ToolResult { .. }));
    }

    #[test]
    fn api_response_text_content() {
        let response = ApiResponse {
            id: "msg_1".to_string(),
            model: "claude-sonnet-4-6".to_string(),
            stop_reason: "end_turn".to_string(),
            content: vec![
                ContentBlock::Text {
                    text: "Hello ".to_string(),
                },
                ContentBlock::Text {
                    text: "world".to_string(),
                },
            ],
            usage: Usage {
                input_tokens: 100,
                output_tokens: 50,
            },
        };
        assert_eq!(response.text_content(), "Hello world");
    }

    #[test]
    fn api_response_tool_uses() {
        let response = ApiResponse {
            id: "msg_2".to_string(),
            model: "claude-sonnet-4-6".to_string(),
            stop_reason: "tool_use".to_string(),
            content: vec![
                ContentBlock::Text {
                    text: "Let me check".to_string(),
                },
                ContentBlock::ToolUse {
                    id: "toolu_1".to_string(),
                    name: "ls".to_string(),
                    input: serde_json::json!({"path": "."}),
                },
                ContentBlock::ToolUse {
                    id: "toolu_2".to_string(),
                    name: "cat".to_string(),
                    input: serde_json::json!({"path": "file.txt"}),
                },
            ],
            usage: Usage {
                input_tokens: 200,
                output_tokens: 100,
            },
        };
        let tools = response.tool_uses();
        assert_eq!(tools.len(), 2);
    }

    #[test]
    fn api_response_as_assistant_message() {
        let response = ApiResponse {
            id: "msg_3".to_string(),
            model: "claude-sonnet-4-6".to_string(),
            stop_reason: "end_turn".to_string(),
            content: vec![ContentBlock::Text {
                text: "done".to_string(),
            }],
            usage: Usage {
                input_tokens: 50,
                output_tokens: 10,
            },
        };
        let msg = response.as_assistant_message();
        assert_eq!(msg.role, Role::Assistant);
        assert_eq!(msg.content, response.content);
    }

    #[test]
    fn content_block_serializes_correctly() {
        let text = ContentBlock::Text {
            text: "hello".to_string(),
        };
        let json = serde_json::to_value(&text).unwrap();
        assert_eq!(json["type"], "text");
        assert_eq!(json["text"], "hello");

        let tool_use = ContentBlock::ToolUse {
            id: "t1".to_string(),
            name: "ls".to_string(),
            input: serde_json::json!({}),
        };
        let json = serde_json::to_value(&tool_use).unwrap();
        assert_eq!(json["type"], "tool_use");
        assert_eq!(json["name"], "ls");

        let tool_result = ContentBlock::ToolResult {
            tool_use_id: "t1".to_string(),
            content: "ok".to_string(),
            is_error: false,
        };
        let json = serde_json::to_value(&tool_result).unwrap();
        assert_eq!(json["type"], "tool_result");
    }

    #[test]
    fn role_display() {
        assert_eq!(format!("{}", Role::User), "user");
        assert_eq!(format!("{}", Role::Assistant), "assistant");
    }
}
