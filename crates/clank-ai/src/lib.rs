pub mod aliases;
pub mod config;
pub mod display;
pub mod global;
pub mod http_client;
pub mod prompt;
pub mod provider;
pub mod streaming;
pub mod tool_use;
pub mod types;

// Re-exports for convenience.
pub use aliases::{provider_for_model, resolve_alias};
pub use config::{AskConfig, ProviderConfig};
pub use display::{ResponseDisplay, format_token_count};
pub use global::{
    AiState, ai_state, init_ai_state, refresh_ai_state, reset_ai_state_for_testing, try_ai_state,
    update_ai_state,
};
pub use http_client::{HttpClient, HttpRequest, HttpResponse, create_http_client};
pub use provider::anthropic::AnthropicProvider;
pub use provider::openai::OpenAiProvider;
pub use provider::openrouter::OpenRouterProvider;
pub use provider::{ModelInfo, Provider, RequestConfig, create_provider};
pub use streaming::{ContentType, Delta, StreamEvent, parse_sse_line};
pub use tool_use::{
    AskError, CancelState, DEFAULT_TOOL_CALL_LIMIT, StreamResult, ToolResult,
    generate_tool_definitions, manifest_to_tool, manifest_to_tools, stream_response,
    tool_definitions_to_json, tool_result_message, tool_use_to_command,
};
pub use types::{ApiError, ApiResponse, ContentBlock, Message, Role, ToolDefinition, Usage};
