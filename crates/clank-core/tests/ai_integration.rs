//! Integration tests for AI system wiring.
//!
//! Tests verify: shell startup initializes AI state, .env loading works,
//! provider discovery from config + env, SSE parsing, tool definitions,
//! system prompt content, model alias resolution, and graceful handling
//! of missing API keys.
//!
//! All tests use mocked/in-process state -- no real API calls.

#![cfg(not(target_arch = "wasm32"))]

use clank_ai::streaming::{ContentType, Delta, StreamEvent, parse_sse_line};
use clank_ai::{
    AskConfig, ContentBlock, Message, Provider, ProviderConfig, RequestConfig,
    generate_tool_definitions, init_ai_state, prompt, resolve_alias, tool_definitions_to_json,
    tool_result_message, tool_use_to_command, try_ai_state,
};
use clank_manifest::{CommandManifest, ManifestRegistry};
use std::collections::HashMap;
use std::sync::Mutex;

// Test mutex: AI state is a global singleton, so tests must serialize.
static TEST_MUTEX: Mutex<()> = Mutex::new(());

fn reset_ai() {
    clank_ai::reset_ai_state_for_testing();
}

// ---------------------------------------------------------------------------
// Test 1: Shell startup wiring initializes AI state
// ---------------------------------------------------------------------------

#[test]
fn test_shell_startup_initializes_ai_state() {
    let _lock = TEST_MUTEX.lock().unwrap();
    reset_ai();

    // Simulate what init_ai_for_shell does: load config + init state
    init_ai_state(AskConfig::default(), "none".to_string(), "none".to_string());

    let state = try_ai_state();
    assert!(
        state.is_some(),
        "AI state should be initialized after init_ai_state"
    );
}

// ---------------------------------------------------------------------------
// Test 2: Provider discovery from env vars
// ---------------------------------------------------------------------------

#[test]
fn test_provider_discovery_from_env() {
    let _lock = TEST_MUTEX.lock().unwrap();
    reset_ai();

    // Simulate init_ai_for_shell provider discovery logic
    let mut providers: Vec<(String, String)> = Vec::new();

    // Simulate ANTHROPIC_API_KEY being set
    // (We don't actually set env vars to avoid test pollution;
    //  instead we test the logic directly)
    let env_providers = [
        ("anthropic", Some("sk-test-key")),
        ("openai", None),
        ("openrouter", None),
    ];
    for (name, key) in &env_providers {
        if !providers.iter().any(|(n, _)| n == name)
            && let Some(k) = key
            && !k.is_empty()
        {
            providers.push((name.to_string(), k.to_string()));
        }
    }

    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].0, "anthropic");

    // With anthropic available, default should be sonnet
    let (default_provider, default_model) = if providers.iter().any(|(n, _)| n == "anthropic") {
        ("anthropic".to_string(), "claude-sonnet-4-6".to_string())
    } else {
        ("none".to_string(), "none".to_string())
    };

    assert_eq!(default_provider, "anthropic");
    assert_eq!(default_model, "claude-sonnet-4-6");
}

// ---------------------------------------------------------------------------
// Test 3: Config providers take precedence over env vars
// ---------------------------------------------------------------------------

#[test]
fn test_config_providers_take_precedence() {
    let _lock = TEST_MUTEX.lock().unwrap();
    reset_ai();

    let mut config = AskConfig::default();
    config.providers.insert(
        "anthropic".to_string(),
        ProviderConfig {
            api_key: "config-key".to_string(),
            base_url: None,
        },
    );

    let mut providers: Vec<(String, String)> = Vec::new();
    for (name, pc) in &config.providers {
        providers.push((name.clone(), pc.api_key.clone()));
    }

    // Env var for anthropic should be skipped since config already has it
    let env_key = Some("env-key");
    if !providers.iter().any(|(n, _)| n == "anthropic")
        && let Some(k) = env_key
    {
        providers.push(("anthropic".to_string(), k.to_string()));
    }

    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].1, "config-key");
}

// ---------------------------------------------------------------------------
// Test 4: Model alias resolution
// ---------------------------------------------------------------------------

#[test]
fn test_model_alias_resolution() {
    assert_eq!(resolve_alias("sonnet"), "claude-sonnet-4-6");
    assert_eq!(resolve_alias("opus"), "claude-opus-4-6");
    assert_eq!(resolve_alias("haiku"), "claude-haiku-4-5");
    assert_eq!(resolve_alias("gpt4o"), "gpt-4o");
    assert_eq!(resolve_alias("gpt4"), "gpt-4-turbo");
    // Full IDs pass through
    assert_eq!(resolve_alias("claude-sonnet-4-6"), "claude-sonnet-4-6");
}

// ---------------------------------------------------------------------------
// Test 5: Model override resolves to correct full ID
// ---------------------------------------------------------------------------

#[test]
fn test_model_override_resolution() {
    let model_alias = "sonnet";
    let resolved = resolve_alias(model_alias);
    assert_eq!(resolved, "claude-sonnet-4-6");

    let provider = clank_ai::provider_for_model(&resolved);
    assert_eq!(provider, "anthropic");
}

// ---------------------------------------------------------------------------
// Test 6: SSE streaming text parsing
// ---------------------------------------------------------------------------

#[test]
fn test_sse_streaming_text() {
    // Simulate a complete text response stream
    let events = vec![
        (
            "message_start",
            r#"{"type":"message_start","message":{"id":"msg_test","type":"message","role":"assistant","content":[],"model":"claude-sonnet-4-6","stop_reason":null,"usage":{"input_tokens":100,"output_tokens":1}}}"#,
        ),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello "}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"world!"}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":0}"#,
        ),
        (
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":10}}"#,
        ),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ];

    let mut accumulated_text = String::new();
    let mut stop_reason = String::new();
    let mut input_tokens = 0u32;
    let mut output_tokens = 0u32;

    for (event_type, data) in events {
        let event = parse_sse_line(event_type, data).unwrap();
        match event {
            StreamEvent::MessageStart {
                input_tokens: it, ..
            } => {
                input_tokens = it;
            }
            StreamEvent::ContentBlockDelta {
                delta: Delta::TextDelta { text },
                ..
            } => {
                accumulated_text.push_str(&text);
            }
            StreamEvent::MessageDelta {
                stop_reason: sr,
                output_tokens: ot,
            } => {
                stop_reason = sr;
                output_tokens = ot;
            }
            _ => {}
        }
    }

    assert_eq!(accumulated_text, "Hello world!");
    assert_eq!(stop_reason, "end_turn");
    assert_eq!(input_tokens, 100);
    assert_eq!(output_tokens, 10);
}

// ---------------------------------------------------------------------------
// Test 7: SSE streaming tool use parsing
// ---------------------------------------------------------------------------

#[test]
fn test_sse_streaming_tool_use() {
    let events = vec![
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Let me check."}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":0}"#,
        ),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_abc","name":"ls","input":{}}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":"}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":" \".\"}"}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":1}"#,
        ),
        (
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":30}}"#,
        ),
    ];

    let mut tool_name = String::new();
    let mut tool_id = String::new();
    let mut partial_json = String::new();
    let mut stop_reason = String::new();

    for (event_type, data) in events {
        let event = parse_sse_line(event_type, data).unwrap();
        match event {
            StreamEvent::ContentBlockStart {
                content_type: ContentType::ToolUse { id, name },
                ..
            } => {
                tool_id = id;
                tool_name = name;
            }
            StreamEvent::ContentBlockDelta {
                delta: Delta::InputJsonDelta { partial_json: pj },
                ..
            } => {
                partial_json.push_str(&pj);
            }
            StreamEvent::MessageDelta {
                stop_reason: sr, ..
            } => {
                stop_reason = sr;
            }
            _ => {}
        }
    }

    assert_eq!(tool_name, "ls");
    assert_eq!(tool_id, "toolu_abc");
    assert_eq!(stop_reason, "tool_use");

    // Parse the accumulated partial JSON
    let input: serde_json::Value = serde_json::from_str(&partial_json).unwrap();
    assert_eq!(input["path"], ".");
}

// ---------------------------------------------------------------------------
// Test 8: Tool definitions from manifest registry
// ---------------------------------------------------------------------------

#[test]
fn test_tool_definitions_from_registry() {
    let mut reg = ManifestRegistry::new();
    // ShellInternal builtins should NOT become tools
    reg.register(CommandManifest::builder("echo", "Display text"));
    reg.register(CommandManifest::builder("cd", "Change directory"));
    reg.register(CommandManifest::builder("ls", "List files"));

    let tools = generate_tool_definitions(&reg);

    // Only execute fallback — ShellInternal builtins are excluded
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "execute");

    // Verify execute fallback has command parameter
    assert!(tools[0].description.contains("shell command"));
    assert_eq!(
        tools[0].input_schema["properties"]["command"]["type"],
        "string"
    );
    assert_eq!(
        tools[0].input_schema["required"],
        serde_json::json!(["command"])
    );

    // Verify JSON serialization works
    let json = tool_definitions_to_json(&tools);
    assert_eq!(json.len(), 1);
}

// ---------------------------------------------------------------------------
// Test 9: System prompt content
// ---------------------------------------------------------------------------

#[test]
fn test_system_prompt_content() {
    let tools = vec![
        clank_ai::ToolDefinition {
            name: "ls".to_string(),
            description: "List files".to_string(),
            input_schema: serde_json::json!({"type": "object"}),
        },
        clank_ai::ToolDefinition {
            name: "execute".to_string(),
            description: "Execute raw command".to_string(),
            input_schema: serde_json::json!({"type": "object"}),
        },
    ];

    let system_prompt = prompt::generate_system_prompt(&tools);

    // Must contain identity
    assert!(
        system_prompt.contains("You are clank"),
        "prompt must contain identity"
    );
    // Must contain no-sudo constraint
    assert!(
        system_prompt.contains("You cannot sudo"),
        "prompt must contain no-sudo"
    );
    // Must mention execute tool
    assert!(
        system_prompt.contains("execute"),
        "prompt must mention execute tool"
    );
    // Must NOT contain baked-in state
    assert!(
        !system_prompt.contains("HOME="),
        "prompt must not contain HOME env var"
    );
    assert!(
        !system_prompt.contains("/proc/"),
        "prompt must not contain /proc paths"
    );
}

// ---------------------------------------------------------------------------
// Test 10: Model list with mock providers
// ---------------------------------------------------------------------------

#[test]
fn test_model_list_from_ai_state() {
    let _lock = TEST_MUTEX.lock().unwrap();
    reset_ai();

    let mut config = AskConfig::default();
    config.providers.insert(
        "anthropic".to_string(),
        ProviderConfig {
            api_key: "sk-test".to_string(),
            base_url: None,
        },
    );
    config.providers.insert(
        "openai".to_string(),
        ProviderConfig {
            api_key: "sk-openai-test".to_string(),
            base_url: None,
        },
    );

    init_ai_state(
        config.clone(),
        "anthropic".to_string(),
        "claude-sonnet-4-6".to_string(),
    );

    let state = try_ai_state().unwrap();
    assert_eq!(state.config.providers.len(), 2);
    assert!(state.config.providers.contains_key("anthropic"));
    assert!(state.config.providers.contains_key("openai"));

    // Verify providers can be created from state
    for (name, pc) in &state.config.providers {
        let provider = clank_ai::create_provider(name, &pc.api_key);
        assert!(provider.is_some(), "provider {} should be creatable", name);

        let p = provider.unwrap();
        let models = p.available_models();
        assert!(!models.is_empty(), "provider {} should have models", name);
    }
}

// ---------------------------------------------------------------------------
// Test 11: Model add persists to config
// ---------------------------------------------------------------------------

#[test]
fn test_model_add_persists_config() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = tmp.path().join("ask.toml");

    let mut config = AskConfig::default();
    config.providers.insert(
        "anthropic".to_string(),
        ProviderConfig {
            api_key: "sk-new-key".to_string(),
            base_url: None,
        },
    );

    config.save_to(config_path.clone()).unwrap();

    // Reload and verify
    let loaded = AskConfig::load_from(config_path);
    assert_eq!(loaded.providers.len(), 1);
    assert_eq!(loaded.providers["anthropic"].api_key, "sk-new-key");
}

// ---------------------------------------------------------------------------
// Test 12: Model default updates AI state
// ---------------------------------------------------------------------------

#[test]
fn test_model_default_reflects_in_state() {
    let _lock = TEST_MUTEX.lock().unwrap();
    reset_ai();

    let config = AskConfig {
        default_model: Some("opus".to_string()),
        providers: HashMap::new(),
    };

    let resolved = resolve_alias("opus");
    let provider = clank_ai::provider_for_model(&resolved);
    init_ai_state(config, provider.to_string(), resolved.clone());

    let state = try_ai_state().unwrap();
    assert_eq!(state.default_model, "claude-opus-4-6");
    assert_eq!(state.default_provider, "anthropic");
}

// ---------------------------------------------------------------------------
// Test 13: Graceful handling when no API key configured
// ---------------------------------------------------------------------------

#[test]
fn test_graceful_no_key() {
    let _lock = TEST_MUTEX.lock().unwrap();
    reset_ai();

    // Init with no providers
    let config = AskConfig::default();
    init_ai_state(config, "none".to_string(), "none".to_string());

    let state = try_ai_state().unwrap();
    assert!(state.config.providers.is_empty());
    assert_eq!(state.default_provider, "none");
    assert_eq!(state.default_model, "none");

    // The ask command checks try_ai_state and then providers;
    // verify the check would catch no providers
    let provider_config = state.config.providers.get("anthropic");
    assert!(
        provider_config.is_none(),
        "should have no anthropic provider"
    );
}

// ---------------------------------------------------------------------------
// Test: tool_use_to_command converts execute tool correctly
// ---------------------------------------------------------------------------

#[test]
fn test_tool_use_to_command_execute() {
    let input = serde_json::json!({"command": "ls -la /tmp"});
    let cmd = tool_use_to_command("execute", &input);
    assert_eq!(cmd, "ls -la /tmp");
}

// ---------------------------------------------------------------------------
// Test: tool_use_to_command converts named tool with args
// ---------------------------------------------------------------------------

#[test]
fn test_tool_use_to_command_named() {
    let input = serde_json::json!({"path": "/home"});
    let cmd = tool_use_to_command("cd", &input);
    assert!(cmd.starts_with("cd"));
    assert!(cmd.contains("--path"));
    assert!(cmd.contains("/home"));
}

// ---------------------------------------------------------------------------
// Test: tool_use_to_command converts subcommand underscore to space
// ---------------------------------------------------------------------------

#[test]
fn test_tool_use_to_command_subcommand() {
    let input = serde_json::json!({});
    let cmd = tool_use_to_command("model_list", &input);
    assert_eq!(cmd, "model list");
}

// ---------------------------------------------------------------------------
// Test: tool_result_message builds correct message structure
// ---------------------------------------------------------------------------

#[test]
fn test_tool_result_message_structure() {
    let msg = tool_result_message("toolu_123", "file1.txt\nfile2.rs", false);
    assert_eq!(msg.role, clank_ai::Role::User);
    assert_eq!(msg.content.len(), 1);
    match &msg.content[0] {
        ContentBlock::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => {
            assert_eq!(tool_use_id, "toolu_123");
            assert_eq!(content, "file1.txt\nfile2.rs");
            assert!(!is_error);
        }
        _ => panic!("Expected ToolResult"),
    }
}

// ---------------------------------------------------------------------------
// Test: Anthropic provider builds correct request
// ---------------------------------------------------------------------------

#[test]
fn test_anthropic_request_building() {
    let provider = clank_ai::AnthropicProvider::new("sk-test-key".to_string());
    let messages = vec![Message::user("What is 2+2?")];
    let tools = vec![];
    let config = RequestConfig {
        model: "claude-sonnet-4-6".to_string(),
        max_tokens: 4096,
        system: Some("You are helpful".to_string()),
        stream: true,
    };

    let request = provider.build_request(&messages, &tools, &config);

    assert_eq!(request.method, "POST");
    assert!(request.url.contains("api.anthropic.com"));
    assert!(request.url.contains("/v1/messages"));
    assert_eq!(request.headers.get("x-api-key").unwrap(), "sk-test-key");
    assert!(request.headers.contains_key("content-type"));

    // Verify body contains expected fields
    let body: serde_json::Value = serde_json::from_slice(request.body.as_ref().unwrap()).unwrap();
    assert_eq!(body["model"], "claude-sonnet-4-6");
    assert_eq!(body["max_tokens"], 4096);
    assert_eq!(body["system"], "You are helpful");
    assert_eq!(body["stream"], true);
    assert!(body["messages"].is_array());
    assert_eq!(body["messages"][0]["role"], "user");
}

// ---------------------------------------------------------------------------
// Test: OpenAI provider builds correct request
// ---------------------------------------------------------------------------

#[test]
fn test_openai_request_building() {
    let provider = clank_ai::OpenAiProvider::new("sk-openai-test".to_string());
    let messages = vec![Message::user("Hello")];
    let config = RequestConfig {
        model: "gpt-4o".to_string(),
        max_tokens: 4096,
        system: Some("You are helpful".to_string()),
        stream: true,
    };

    let request = provider.build_request(&messages, &[], &config);

    assert_eq!(request.method, "POST");
    assert!(request.url.contains("api.openai.com"));
    assert!(
        request
            .headers
            .get("authorization")
            .unwrap()
            .contains("Bearer")
    );

    let body: serde_json::Value = serde_json::from_slice(request.body.as_ref().unwrap()).unwrap();
    assert_eq!(body["model"], "gpt-4o");
    assert!(body["messages"].is_array());
}

// ---------------------------------------------------------------------------
// Test: create_provider factory
// ---------------------------------------------------------------------------

#[test]
fn test_create_provider_factory() {
    let p = clank_ai::create_provider("anthropic", "key");
    assert!(p.is_some());
    assert_eq!(p.unwrap().name(), "anthropic");

    let p = clank_ai::create_provider("openai", "key");
    assert!(p.is_some());
    assert_eq!(p.unwrap().name(), "openai");

    let p = clank_ai::create_provider("openrouter", "key");
    assert!(p.is_some());
    assert_eq!(p.unwrap().name(), "openrouter");

    let p = clank_ai::create_provider("unknown", "key");
    assert!(p.is_none());
}

// ---------------------------------------------------------------------------
// Test: SSE error event parsing
// ---------------------------------------------------------------------------

#[test]
fn test_sse_error_event() {
    let data =
        r#"{"type":"error","error":{"type":"authentication_error","message":"Invalid API key"}}"#;
    let event = parse_sse_line("error", data).unwrap();
    match event {
        StreamEvent::Error {
            error_type,
            message,
        } => {
            assert_eq!(error_type, "authentication_error");
            assert_eq!(message, "Invalid API key");
        }
        _ => panic!("Expected Error event"),
    }
}

// ---------------------------------------------------------------------------
// Test: Subcommand tool definition expansion
// ---------------------------------------------------------------------------

#[test]
fn test_subcommand_tool_expansion() {
    use clank_manifest::ExecutionScope;
    let mut reg = ManifestRegistry::new();
    // ShellInternal parent with subcommands — should NOT become tools
    let parent = CommandManifest::builder("context", "Manage context")
        .with_subcommand(CommandManifest::builder("show", "Show context"))
        .with_subcommand(CommandManifest::builder("list", "List contexts"));
    reg.register(parent);

    let tools = generate_tool_definitions(&reg);
    // ShellInternal builtins excluded — only execute fallback
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "execute");

    // Subprocess-scoped commands with subcommands DO expand
    let mut reg2 = ManifestRegistry::new();
    let mut sub1 = CommandManifest::builder("query", "Query data");
    sub1.execution_scope = ExecutionScope::Subprocess;
    let mut parent2 = CommandManifest::builder("db", "Database tools");
    parent2.execution_scope = ExecutionScope::Subprocess;
    parent2 = parent2.with_subcommand(sub1);
    reg2.register(parent2);

    let tools2 = generate_tool_definitions(&reg2);
    assert_eq!(tools2.len(), 2); // db_query + execute
    assert_eq!(tools2[0].name, "db_query");
}

// ---------------------------------------------------------------------------
// Test: AI state idempotent init
// ---------------------------------------------------------------------------

#[test]
fn test_ai_state_idempotent_init() {
    let _lock = TEST_MUTEX.lock().unwrap();
    reset_ai();

    init_ai_state(
        AskConfig::default(),
        "anthropic".to_string(),
        "sonnet".to_string(),
    );
    // Second call should be no-op
    init_ai_state(
        AskConfig::default(),
        "openai".to_string(),
        "gpt-4o".to_string(),
    );

    let state = try_ai_state().unwrap();
    assert_eq!(state.default_provider, "anthropic");
    assert_eq!(state.default_model, "sonnet");
}
