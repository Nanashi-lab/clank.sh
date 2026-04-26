use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use crate::display::ResponseDisplay;
use crate::http_client::HttpResponse;
use crate::provider::Provider;
use crate::streaming::{ContentType, Delta, StreamEvent};
use crate::types::{ApiError, ContentBlock, Message, Role, Usage};

/// Errors specific to the ask command / tool use loop.
#[derive(Debug, thiserror::Error)]
pub enum AskError {
    #[error("API error: {0}")]
    Api(#[from] ApiError),

    #[error("Session aborted by user (Ctrl+C)")]
    SessionAborted,

    #[error("Unexpected stop reason: {0}")]
    UnexpectedStopReason(String),

    #[error("Stream ended without message_stop")]
    IncompleteStream,

    #[error("JSON validation failed: response is not valid JSON")]
    JsonValidationFailed,

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Cancellation state machine for Ctrl+C handling.
///
/// 0 = normal, 1 = tool cancelled (first Ctrl+C), 2 = session abort (second Ctrl+C within 2s).
pub struct CancelState {
    state: Arc<AtomicU8>,
}

/// State values for the cancel state machine.
pub const CANCEL_NORMAL: u8 = 0;
pub const CANCEL_TOOL: u8 = 1;
pub const CANCEL_SESSION: u8 = 2;

impl CancelState {
    pub fn new() -> Self {
        Self {
            state: Arc::new(AtomicU8::new(CANCEL_NORMAL)),
        }
    }

    /// Get the current cancellation state.
    pub fn get(&self) -> u8 {
        self.state.load(Ordering::SeqCst)
    }

    /// Signal a Ctrl+C event. Returns the NEW state after transition.
    ///
    /// 0 -> 1 (cancel tool), 1 -> 2 (abort session), 2 stays 2.
    pub fn signal_ctrlc(&self) -> u8 {
        let prev = self.state.fetch_add(1, Ordering::SeqCst);
        let new = (prev + 1).min(CANCEL_SESSION);
        // Clamp to CANCEL_SESSION
        self.state.store(new, Ordering::SeqCst);
        new
    }

    /// Reset to normal after a tool cancellation has been handled.
    pub fn reset_to_normal(&self) {
        self.state.store(CANCEL_NORMAL, Ordering::SeqCst);
    }

    /// Get a clone of the inner Arc for sharing with signal handlers.
    pub fn clone_inner(&self) -> Arc<AtomicU8> {
        self.state.clone()
    }

    /// Check if the session should be aborted.
    pub fn is_session_aborted(&self) -> bool {
        self.get() >= CANCEL_SESSION
    }

    /// Check if the current tool should be cancelled.
    pub fn is_tool_cancelled(&self) -> bool {
        self.get() >= CANCEL_TOOL
    }
}

impl Default for CancelState {
    fn default() -> Self {
        Self::new()
    }
}

/// Result of a tool execution.
pub struct ToolResult {
    pub tool_use_id: String,
    pub content: String,
    pub is_error: bool,
}

/// Result of streaming a response: accumulated API response content + timing.
pub struct StreamResult {
    pub content: Vec<ContentBlock>,
    pub stop_reason: String,
    pub usage: Usage,
    pub duration: Duration,
    pub message_id: String,
    pub model: String,
}

/// Accumulated state while parsing an SSE stream.
struct StreamAccumulator {
    message_id: String,
    model: String,
    content_blocks: Vec<ContentBlockBuilder>,
    stop_reason: String,
    input_tokens: u32,
    output_tokens: u32,
}

/// Builder for a content block being streamed in.
enum ContentBlockBuilder {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        partial_json: String,
    },
}

impl StreamAccumulator {
    fn new() -> Self {
        Self {
            message_id: String::new(),
            model: String::new(),
            content_blocks: Vec::new(),
            stop_reason: String::new(),
            input_tokens: 0,
            output_tokens: 0,
        }
    }

    fn handle_event(&mut self, event: StreamEvent, display: &mut ResponseDisplay) {
        match event {
            StreamEvent::MessageStart {
                message_id,
                model,
                input_tokens,
            } => {
                self.message_id = message_id;
                self.model = model;
                self.input_tokens = input_tokens;
            }
            StreamEvent::ContentBlockStart {
                index,
                content_type,
            } => {
                // Ensure we have enough slots
                while self.content_blocks.len() <= index {
                    self.content_blocks.push(ContentBlockBuilder::Text {
                        text: String::new(),
                    });
                }
                match content_type {
                    ContentType::Text => {
                        self.content_blocks[index] = ContentBlockBuilder::Text {
                            text: String::new(),
                        };
                    }
                    ContentType::ToolUse { id, name } => {
                        self.content_blocks[index] = ContentBlockBuilder::ToolUse {
                            id,
                            name,
                            partial_json: String::new(),
                        };
                    }
                }
            }
            StreamEvent::ContentBlockDelta { index, delta } => {
                if index < self.content_blocks.len() {
                    match (&mut self.content_blocks[index], delta) {
                        (
                            ContentBlockBuilder::Text { text },
                            Delta::TextDelta { text: new_text },
                        ) => {
                            display.print_token(&new_text);
                            text.push_str(&new_text);
                        }
                        (
                            ContentBlockBuilder::ToolUse { partial_json, .. },
                            Delta::InputJsonDelta {
                                partial_json: new_json,
                            },
                        ) => {
                            partial_json.push_str(&new_json);
                        }
                        _ => {
                            // Mismatched delta type -- ignore gracefully
                        }
                    }
                }
            }
            StreamEvent::ContentBlockStop { .. } => {
                // Block complete -- nothing to do until we finalize
            }
            StreamEvent::MessageDelta {
                stop_reason,
                output_tokens,
            } => {
                self.stop_reason = stop_reason;
                self.output_tokens = output_tokens;
            }
            StreamEvent::MessageStop => {
                // Stream complete
            }
            StreamEvent::Ping => {}
            StreamEvent::Error {
                error_type,
                message,
            } => {
                // Log error but don't fail here -- caller will check
                eprintln!("Stream error: {} - {}", error_type, message);
            }
        }
    }

    fn finalize(self) -> StreamResult {
        let content = self
            .content_blocks
            .into_iter()
            .map(|block| match block {
                ContentBlockBuilder::Text { text } => ContentBlock::Text { text },
                ContentBlockBuilder::ToolUse {
                    id,
                    name,
                    partial_json,
                } => {
                    let input = if partial_json.is_empty() {
                        serde_json::json!({})
                    } else {
                        serde_json::from_str(&partial_json).unwrap_or(serde_json::json!({}))
                    };
                    ContentBlock::ToolUse { id, name, input }
                }
            })
            .collect();

        StreamResult {
            content,
            stop_reason: self.stop_reason,
            usage: Usage {
                input_tokens: self.input_tokens,
                output_tokens: self.output_tokens,
            },
            duration: Duration::ZERO, // Set by caller
            message_id: self.message_id,
            model: self.model,
        }
    }
}

/// Stream an SSE response, parsing events and accumulating content.
///
/// Displays text tokens via the display as they arrive.
/// Returns the accumulated response content and timing.
pub async fn stream_response(
    provider: &dyn Provider,
    response: HttpResponse,
    display: &mut ResponseDisplay,
) -> Result<StreamResult, AskError> {
    use futures::StreamExt;

    let start = Instant::now();
    let mut accum = StreamAccumulator::new();
    let mut body = response.body;

    // Buffer for SSE line parsing
    let mut buffer = String::new();
    let mut current_event_type = String::new();

    while let Some(chunk_result) = body.next().await {
        let chunk = chunk_result.map_err(AskError::Api)?;
        buffer.push_str(&String::from_utf8_lossy(&chunk));

        // Process complete SSE lines
        while let Some(line_end) = buffer.find('\n') {
            let line = buffer[..line_end].trim_end_matches('\r').to_string();
            buffer = buffer[line_end + 1..].to_string();

            if line.is_empty() {
                // Empty line = end of event
                continue;
            }

            if let Some(event_type) = line.strip_prefix("event: ") {
                current_event_type = event_type.to_string();
            } else if let Some(data) = line.strip_prefix("data: ")
                && !current_event_type.is_empty()
            {
                match provider.parse_sse_event(&current_event_type, data) {
                    Ok(event) => {
                        let is_stop = matches!(&event, StreamEvent::MessageStop);
                        accum.handle_event(event, display);
                        if is_stop {
                            let mut result = accum.finalize();
                            result.duration = start.elapsed();
                            return Ok(result);
                        }
                    }
                    Err(e) => {
                        // Log parse errors but continue streaming
                        eprintln!("SSE parse error: {}", e);
                    }
                }
                current_event_type.clear();
            }
        }
    }

    // Stream ended without message_stop
    let mut result = accum.finalize();
    result.duration = start.elapsed();
    Ok(result)
}

/// Build a tool_result message for sending back to the API.
pub fn tool_result_message(tool_use_id: &str, content: &str, is_error: bool) -> Message {
    Message {
        role: Role::User,
        content: vec![ContentBlock::ToolResult {
            tool_use_id: tool_use_id.to_string(),
            content: content.to_string(),
            is_error,
        }],
    }
}

/// Convert a tool_use ContentBlock into a command string for shell execution.
///
/// If the tool name is "execute", uses the `command` field from input.
/// Otherwise, reconstructs a command from the tool name (converting underscores
/// back to spaces for subcommands) and args from input.
pub fn tool_use_to_command(name: &str, input: &serde_json::Value) -> String {
    if name == "execute" {
        return input["command"].as_str().unwrap_or("").to_string();
    }

    // Convert tool name back to command: model_list -> "model list"
    let command_name = name.replace('_', " ");

    // Build args from input object
    let mut parts = vec![command_name];
    if let Some(obj) = input.as_object() {
        for (key, value) in obj {
            match value {
                serde_json::Value::Bool(true) => {
                    parts.push(format!("--{}", key));
                }
                serde_json::Value::Bool(false) => {
                    // Skip false boolean flags
                }
                serde_json::Value::String(s) => {
                    parts.push(format!("--{}", key));
                    parts.push(s.clone());
                }
                serde_json::Value::Number(n) => {
                    parts.push(format!("--{}", key));
                    parts.push(n.to_string());
                }
                serde_json::Value::Array(arr) => {
                    for item in arr {
                        if let Some(s) = item.as_str() {
                            parts.push(s.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }

    parts.join(" ")
}

/// The default soft limit for tool calls before prompting user.
pub const DEFAULT_TOOL_CALL_LIMIT: usize = 10;

#[cfg(test)]
mod tests {
    use super::*;

    // -- CancelState tests --

    #[test]
    fn cancel_state_starts_normal() {
        let cs = CancelState::new();
        assert_eq!(cs.get(), CANCEL_NORMAL);
        assert!(!cs.is_tool_cancelled());
        assert!(!cs.is_session_aborted());
    }

    #[test]
    fn cancel_state_first_ctrlc_cancels_tool() {
        let cs = CancelState::new();
        let new = cs.signal_ctrlc();
        assert_eq!(new, CANCEL_TOOL);
        assert!(cs.is_tool_cancelled());
        assert!(!cs.is_session_aborted());
    }

    #[test]
    fn cancel_state_second_ctrlc_aborts_session() {
        let cs = CancelState::new();
        cs.signal_ctrlc();
        let new = cs.signal_ctrlc();
        assert_eq!(new, CANCEL_SESSION);
        assert!(cs.is_session_aborted());
    }

    #[test]
    fn cancel_state_does_not_exceed_session_abort() {
        let cs = CancelState::new();
        cs.signal_ctrlc();
        cs.signal_ctrlc();
        cs.signal_ctrlc(); // Third Ctrl+C
        assert_eq!(cs.get(), CANCEL_SESSION);
    }

    #[test]
    fn cancel_state_reset_to_normal() {
        let cs = CancelState::new();
        cs.signal_ctrlc();
        assert!(cs.is_tool_cancelled());
        cs.reset_to_normal();
        assert_eq!(cs.get(), CANCEL_NORMAL);
        assert!(!cs.is_tool_cancelled());
    }

    #[test]
    fn cancel_state_clone_inner_shares_state() {
        let cs = CancelState::new();
        let inner = cs.clone_inner();
        inner.store(CANCEL_TOOL, Ordering::SeqCst);
        assert!(cs.is_tool_cancelled());
    }

    // -- tool_result_message tests --

    #[test]
    fn tool_result_message_success() {
        let msg = tool_result_message("toolu_123", "output text", false);
        assert_eq!(msg.role, Role::User);
        assert_eq!(msg.content.len(), 1);
        match &msg.content[0] {
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                is_error,
            } => {
                assert_eq!(tool_use_id, "toolu_123");
                assert_eq!(content, "output text");
                assert!(!is_error);
            }
            _ => panic!("Expected ToolResult"),
        }
    }

    #[test]
    fn tool_result_message_error() {
        let msg = tool_result_message("toolu_456", "error msg", true);
        match &msg.content[0] {
            ContentBlock::ToolResult { is_error, .. } => {
                assert!(is_error);
            }
            _ => panic!("Expected ToolResult"),
        }
    }

    // -- tool_use_to_command tests --

    #[test]
    fn tool_use_execute_extracts_command() {
        let input = serde_json::json!({"command": "ls -la /tmp"});
        let cmd = tool_use_to_command("execute", &input);
        assert_eq!(cmd, "ls -la /tmp");
    }

    #[test]
    fn tool_use_execute_missing_command_returns_empty() {
        let input = serde_json::json!({});
        let cmd = tool_use_to_command("execute", &input);
        assert_eq!(cmd, "");
    }

    #[test]
    fn tool_use_named_command_simple() {
        let input = serde_json::json!({"path": "."});
        let cmd = tool_use_to_command("ls", &input);
        assert!(cmd.starts_with("ls"));
        assert!(cmd.contains("--path"));
        assert!(cmd.contains("."));
    }

    #[test]
    fn tool_use_subcommand_converts_underscore() {
        let input = serde_json::json!({});
        let cmd = tool_use_to_command("model_list", &input);
        assert_eq!(cmd, "model list");
    }

    #[test]
    fn tool_use_boolean_flags() {
        let input = serde_json::json!({"all": true, "long": false});
        let cmd = tool_use_to_command("ls", &input);
        assert!(cmd.contains("--all"));
        assert!(!cmd.contains("--long"));
    }

    // -- StreamAccumulator tests --

    #[test]
    fn accumulator_handles_text_stream() {
        let mut accum = StreamAccumulator::new();
        let mut display = ResponseDisplay::new("test", false);

        accum.handle_event(
            StreamEvent::MessageStart {
                message_id: "msg_1".to_string(),
                model: "claude-sonnet-4-6".to_string(),
                input_tokens: 100,
            },
            &mut display,
        );

        accum.handle_event(
            StreamEvent::ContentBlockStart {
                index: 0,
                content_type: ContentType::Text,
            },
            &mut display,
        );

        accum.handle_event(
            StreamEvent::ContentBlockDelta {
                index: 0,
                delta: Delta::TextDelta {
                    text: "Hello ".to_string(),
                },
            },
            &mut display,
        );

        accum.handle_event(
            StreamEvent::ContentBlockDelta {
                index: 0,
                delta: Delta::TextDelta {
                    text: "world".to_string(),
                },
            },
            &mut display,
        );

        accum.handle_event(StreamEvent::ContentBlockStop { index: 0 }, &mut display);

        accum.handle_event(
            StreamEvent::MessageDelta {
                stop_reason: "end_turn".to_string(),
                output_tokens: 10,
            },
            &mut display,
        );

        let result = accum.finalize();
        assert_eq!(result.message_id, "msg_1");
        assert_eq!(result.content.len(), 1);
        match &result.content[0] {
            ContentBlock::Text { text } => assert_eq!(text, "Hello world"),
            _ => panic!("Expected Text"),
        }
        assert_eq!(result.stop_reason, "end_turn");
        assert_eq!(result.usage.input_tokens, 100);
        assert_eq!(result.usage.output_tokens, 10);
    }

    #[test]
    fn accumulator_handles_tool_use_stream() {
        let mut accum = StreamAccumulator::new();
        let mut display = ResponseDisplay::new("test", false);

        accum.handle_event(
            StreamEvent::MessageStart {
                message_id: "msg_2".to_string(),
                model: "sonnet".to_string(),
                input_tokens: 200,
            },
            &mut display,
        );

        // Text block first
        accum.handle_event(
            StreamEvent::ContentBlockStart {
                index: 0,
                content_type: ContentType::Text,
            },
            &mut display,
        );
        accum.handle_event(
            StreamEvent::ContentBlockDelta {
                index: 0,
                delta: Delta::TextDelta {
                    text: "Let me check".to_string(),
                },
            },
            &mut display,
        );
        accum.handle_event(StreamEvent::ContentBlockStop { index: 0 }, &mut display);

        // Tool use block
        accum.handle_event(
            StreamEvent::ContentBlockStart {
                index: 1,
                content_type: ContentType::ToolUse {
                    id: "toolu_xxx".to_string(),
                    name: "ls".to_string(),
                },
            },
            &mut display,
        );
        accum.handle_event(
            StreamEvent::ContentBlockDelta {
                index: 1,
                delta: Delta::InputJsonDelta {
                    partial_json: r#"{"path":"#.to_string(),
                },
            },
            &mut display,
        );
        accum.handle_event(
            StreamEvent::ContentBlockDelta {
                index: 1,
                delta: Delta::InputJsonDelta {
                    partial_json: r#" "."}"#.to_string(),
                },
            },
            &mut display,
        );
        accum.handle_event(StreamEvent::ContentBlockStop { index: 1 }, &mut display);

        accum.handle_event(
            StreamEvent::MessageDelta {
                stop_reason: "tool_use".to_string(),
                output_tokens: 50,
            },
            &mut display,
        );

        let result = accum.finalize();
        assert_eq!(result.content.len(), 2);
        match &result.content[0] {
            ContentBlock::Text { text } => assert_eq!(text, "Let me check"),
            _ => panic!("Expected Text"),
        }
        match &result.content[1] {
            ContentBlock::ToolUse { id, name, input } => {
                assert_eq!(id, "toolu_xxx");
                assert_eq!(name, "ls");
                assert_eq!(input["path"], ".");
            }
            _ => panic!("Expected ToolUse"),
        }
        assert_eq!(result.stop_reason, "tool_use");
    }

    #[test]
    fn accumulator_handles_empty_tool_input() {
        let mut accum = StreamAccumulator::new();
        let mut display = ResponseDisplay::new("test", false);

        accum.handle_event(
            StreamEvent::ContentBlockStart {
                index: 0,
                content_type: ContentType::ToolUse {
                    id: "toolu_1".to_string(),
                    name: "pwd".to_string(),
                },
            },
            &mut display,
        );
        accum.handle_event(StreamEvent::ContentBlockStop { index: 0 }, &mut display);

        let result = accum.finalize();
        match &result.content[0] {
            ContentBlock::ToolUse { input, .. } => {
                assert_eq!(*input, serde_json::json!({}));
            }
            _ => panic!("Expected ToolUse"),
        }
    }

    #[test]
    fn accumulator_handles_ping_gracefully() {
        let mut accum = StreamAccumulator::new();
        let mut display = ResponseDisplay::new("test", false);
        accum.handle_event(StreamEvent::Ping, &mut display);
        let result = accum.finalize();
        assert!(result.content.is_empty());
    }
}
