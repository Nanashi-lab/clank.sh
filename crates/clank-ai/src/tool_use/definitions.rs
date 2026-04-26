use clank_manifest::{CommandManifest, ExecutionScope, ManifestRegistry};

use crate::types::ToolDefinition;

/// Convert a single command manifest into a ToolDefinition.
///
/// Description is composed from synopsis + help_text.
/// input_schema: if the manifest has an input_schema string, parse it as JSON;
/// otherwise use an empty object schema.
pub fn manifest_to_tool(manifest: &CommandManifest) -> ToolDefinition {
    let description = if manifest.help_text.is_empty() {
        manifest.synopsis.clone()
    } else {
        format!("{}\n\n{}", manifest.synopsis, manifest.help_text)
    };

    let input_schema = match &manifest.input_schema {
        Some(schema_str) => serde_json::from_str(schema_str)
            .unwrap_or_else(|_| serde_json::json!({"type": "object", "properties": {}})),
        None => serde_json::json!({"type": "object", "properties": {}}),
    };

    ToolDefinition {
        name: manifest.name.clone(),
        description,
        input_schema,
    }
}

/// Convert a command manifest into one or more ToolDefinitions.
///
/// If the manifest has subcommands, each becomes a separate tool with
/// `{parent}_{sub}` naming. If no subcommands, returns a single tool.
pub fn manifest_to_tools(manifest: &CommandManifest) -> Vec<ToolDefinition> {
    if manifest.subcommands.is_empty() {
        vec![manifest_to_tool(manifest)]
    } else {
        manifest
            .subcommands
            .iter()
            .map(|sub| {
                let mut tool = manifest_to_tool(sub);
                tool.name = format!("{}_{}", manifest.name, sub.name);
                tool
            })
            .collect()
    }
}

/// Generate tool definitions from the registry.
///
/// Per README: the AI tool surface consists of `Subprocess`-scoped commands only.
/// Shell builtins (ShellInternal, ParentShell) are NOT exposed as individual tools —
/// the AI invokes them through the `execute` tool, just like any Unix process runs
/// commands. The tool surface expands when users `grease install` scripts/prompts/MCP tools.
pub fn generate_tool_definitions(registry: &ManifestRegistry) -> Vec<ToolDefinition> {
    let mut manifests: Vec<CommandManifest> = registry.all().cloned().collect();
    manifests.extend(load_installed_manifests());

    manifests.sort_by(|a, b| a.name.cmp(&b.name));
    manifests.dedup_by(|a, b| a.name == b.name);

    let mut tools: Vec<ToolDefinition> = manifests
        .iter()
        .filter(|m| m.execution_scope == ExecutionScope::Subprocess)
        .flat_map(manifest_to_tools)
        .collect();

    // The execute tool: how the AI runs any shell command
    tools.push(ToolDefinition {
        name: "execute".to_string(),
        description: "Execute a shell command and return its output.".to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The shell command to execute"
                }
            },
            "required": ["command"]
        }),
    });

    tools
}

fn load_installed_manifests() -> Vec<CommandManifest> {
    #[cfg(target_family = "wasm")]
    {
        Vec::new()
    }

    #[cfg(not(target_family = "wasm"))]
    {
        let data_dir = std::env::var("CLANK_GREASE_DATA_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| {
                dirs::data_dir()
                    .unwrap_or_else(|| {
                        std::path::PathBuf::from(
                            std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()),
                        )
                        .join(".local")
                        .join("share")
                    })
                    .join("clank")
                    .join("grease")
            });
        let manifests_dir = data_dir.join("manifests");
        let Ok(entries) = std::fs::read_dir(manifests_dir) else {
            return Vec::new();
        };

        let mut manifests = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }

            let Ok(raw) = std::fs::read_to_string(path) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<CommandManifest>(&raw) else {
                continue;
            };
            manifests.push(manifest);
        }
        manifests
    }
}

/// Convert tool definitions to JSON values for API request bodies.
pub fn tool_definitions_to_json(tools: &[ToolDefinition]) -> Vec<serde_json::Value> {
    tools
        .iter()
        .map(|tool| serde_json::to_value(tool).expect("ToolDefinition serialization failed"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simple_manifest(name: &str, synopsis: &str) -> CommandManifest {
        CommandManifest::builder(name, synopsis)
    }

    fn manifest_with_help(name: &str, synopsis: &str, help: &str) -> CommandManifest {
        let mut m = CommandManifest::builder(name, synopsis);
        m.help_text = help.to_string();
        m
    }

    fn manifest_with_schema(name: &str, synopsis: &str, schema: &str) -> CommandManifest {
        let mut m = CommandManifest::builder(name, synopsis);
        m.input_schema = Some(schema.to_string());
        m
    }

    // -- manifest_to_tool tests --

    #[test]
    fn tool_use_manifest_to_tool_basic() {
        let m = simple_manifest("echo", "Display a line of text");
        let tool = manifest_to_tool(&m);
        assert_eq!(tool.name, "echo");
        assert_eq!(tool.description, "Display a line of text");
        // Empty object schema when no input_schema
        assert_eq!(
            tool.input_schema,
            serde_json::json!({"type": "object", "properties": {}})
        );
    }

    #[test]
    fn tool_use_manifest_to_tool_with_help_text() {
        let m = manifest_with_help("cd", "Change directory", "Usage: cd [dir]");
        let tool = manifest_to_tool(&m);
        assert_eq!(tool.description, "Change directory\n\nUsage: cd [dir]");
    }

    #[test]
    fn tool_use_manifest_to_tool_with_input_schema() {
        let schema = r#"{"type":"object","properties":{"path":{"type":"string"}}}"#;
        let m = manifest_with_schema("cd", "Change directory", schema);
        let tool = manifest_to_tool(&m);
        assert_eq!(
            tool.input_schema,
            serde_json::json!({"type":"object","properties":{"path":{"type":"string"}}})
        );
    }

    #[test]
    fn tool_use_manifest_to_tool_empty_help_no_double_newline() {
        let m = simple_manifest("pwd", "Print working directory");
        let tool = manifest_to_tool(&m);
        // Description should be just the synopsis, no trailing newlines
        assert_eq!(tool.description, "Print working directory");
    }

    // -- manifest_to_tools tests --

    #[test]
    fn tool_use_manifest_to_tools_no_subcommands() {
        let m = simple_manifest("pwd", "Print working directory");
        let tools = manifest_to_tools(&m);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "pwd");
    }

    #[test]
    fn tool_use_manifest_to_tools_with_subcommands() {
        let sub1 = simple_manifest("show", "Show context");
        let sub2 = simple_manifest("list", "List contexts");
        let parent = CommandManifest::builder("context", "Manage context")
            .with_subcommand(sub1)
            .with_subcommand(sub2);
        let tools = manifest_to_tools(&parent);
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].name, "context_show");
        assert_eq!(tools[1].name, "context_list");
    }

    #[test]
    fn tool_use_subcommand_naming_uses_underscore() {
        let sub = simple_manifest("list", "List models");
        let parent = CommandManifest::builder("model", "Model management").with_subcommand(sub);
        let tools = manifest_to_tools(&parent);
        assert_eq!(tools[0].name, "model_list");
        // Must not use dot or slash
        assert!(!tools[0].name.contains('.'));
        assert!(!tools[0].name.contains('/'));
    }

    // -- generate_tool_definitions tests --

    fn subprocess_manifest(name: &str, synopsis: &str) -> CommandManifest {
        let mut m = CommandManifest::builder(name, synopsis);
        m.execution_scope = ExecutionScope::Subprocess;
        m
    }

    #[test]
    fn tool_use_generate_only_includes_subprocess_scoped() {
        let mut reg = ManifestRegistry::new();
        // ShellInternal (default) — should be excluded
        reg.register(simple_manifest("echo", "Echo text"));
        // Subprocess — should be included
        reg.register(subprocess_manifest("my-script", "A script"));
        let tools = generate_tool_definitions(&reg);
        // 1 subprocess command + execute fallback = 2
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].name, "my-script");
        assert_eq!(tools[1].name, "execute");
    }

    #[test]
    fn tool_use_generate_includes_execute_fallback() {
        let reg = ManifestRegistry::new();
        let tools = generate_tool_definitions(&reg);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "execute");
        assert!(tools[0].description.contains("shell command"));
        assert_eq!(
            tools[0].input_schema["properties"]["command"]["type"],
            "string"
        );
        assert_eq!(
            tools[0].input_schema["required"],
            serde_json::json!(["command"])
        );
    }

    #[test]
    fn tool_use_generate_excludes_shell_internal() {
        let mut reg = ManifestRegistry::new();
        reg.register(simple_manifest("cd", "Change dir"));
        reg.register(simple_manifest("export", "Export vars"));
        let tools = generate_tool_definitions(&reg);
        // Only execute fallback — builtins excluded
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "execute");
    }

    // -- tool_definitions_to_json tests --

    #[test]
    fn tool_use_to_json_serializes_correctly() {
        let tool = ToolDefinition {
            name: "test".to_string(),
            description: "A test tool".to_string(),
            input_schema: serde_json::json!({"type": "object", "properties": {}}),
        };
        let json = tool_definitions_to_json(&[tool]);
        assert_eq!(json.len(), 1);
        assert_eq!(json[0]["name"], "test");
        assert_eq!(json[0]["description"], "A test tool");
        assert_eq!(json[0]["input_schema"]["type"], "object");
    }
}
