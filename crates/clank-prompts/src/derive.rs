use crate::PromptSpec;
use std::collections::BTreeSet;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptArtifactKind {
    Shebang,
    GeneratedScript,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptArtifact {
    pub command_name: String,
    pub kind: PromptArtifactKind,
    pub content: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PromptDerivationError {
    #[error("prompt command name cannot be empty after normalization")]
    EmptyCommandName,

    #[error("prompt command name `{command_name}` collides with existing executable")]
    CommandNameCollision { command_name: String },

    #[error("unable to derive fallback name from source path `{path}`")]
    MissingFallbackName { path: String },
}

pub fn derive_prompt_artifact(
    spec: &PromptSpec,
    body: &str,
    source_path: &Path,
    existing_names: &BTreeSet<String>,
) -> Result<PromptArtifact, PromptDerivationError> {
    let command_name = derive_command_name(spec, source_path)?;
    ensure_command_name_available(&command_name, existing_names)?;

    if spec.arguments.is_empty() {
        return Ok(PromptArtifact {
            command_name,
            kind: PromptArtifactKind::Shebang,
            content: derive_shebang_artifact(body),
        });
    }

    let content = derive_parameterized_script(spec, body, &command_name);
    Ok(PromptArtifact {
        command_name,
        kind: PromptArtifactKind::GeneratedScript,
        content,
    })
}

pub fn derive_command_name(
    spec: &PromptSpec,
    source_path: &Path,
) -> Result<String, PromptDerivationError> {
    if !spec.name.trim().is_empty() {
        return normalize_command_name(&spec.name);
    }

    let fallback = source_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::trim)
        .filter(|stem| !stem.is_empty())
        .ok_or_else(|| PromptDerivationError::MissingFallbackName {
            path: source_path.display().to_string(),
        })?;

    normalize_command_name(fallback)
}

pub fn normalize_command_name(name: &str) -> Result<String, PromptDerivationError> {
    let mut normalized = String::with_capacity(name.len());
    let mut previous_was_dash = false;

    for ch in name.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            normalized.push(lower);
            previous_was_dash = false;
            continue;
        }

        if !previous_was_dash {
            normalized.push('-');
            previous_was_dash = true;
        }
    }

    let normalized = normalized.trim_matches('-').to_string();
    if normalized.is_empty() {
        return Err(PromptDerivationError::EmptyCommandName);
    }

    Ok(normalized)
}

pub fn ensure_command_name_available(
    command_name: &str,
    existing_names: &BTreeSet<String>,
) -> Result<(), PromptDerivationError> {
    if existing_names.contains(command_name) {
        return Err(PromptDerivationError::CommandNameCollision {
            command_name: command_name.to_string(),
        });
    }

    Ok(())
}

fn derive_shebang_artifact(body: &str) -> String {
    let mut content = String::from("#!/usr/bin/env ask\n");
    content.push_str(body);
    if !content.ends_with('\n') {
        content.push('\n');
    }
    content
}

fn derive_parameterized_script(spec: &PromptSpec, body: &str, command_name: &str) -> String {
    let mut script = String::from("#!/usr/bin/env bash\nset -euo pipefail\n\n");
    script.push_str("declare -A ARG_VALUES=()\n\n");

    for arg in &spec.arguments {
        let shell_var = shell_var_name(&arg.name);
        if let Some(default) = &arg.default {
            script.push_str(&format!("{shell_var}={}\n", shell_single_quote(default)));
        } else {
            script.push_str(&format!("{shell_var}=\"\"\n"));
        }
    }

    script.push_str("\nwhile [[ $# -gt 0 ]]; do\n");
    script.push_str("  case \"$1\" in\n");
    for arg in &spec.arguments {
        let shell_var = shell_var_name(&arg.name);
        script.push_str(&format!(
            "    --{})\n      [[ $# -lt 2 ]] && {{ echo \"missing value for --{}\" >&2; exit 2; }}\n      {shell_var}=\"$2\"\n      shift 2\n      ;;\n",
            arg.name, arg.name
        ));
    }
    script.push_str("    *)\n      echo \"unknown argument: $1\" >&2\n      exit 2\n      ;;\n");
    script.push_str("  esac\ndone\n\n");

    let required_args: Vec<&str> = spec
        .arguments
        .iter()
        .filter(|arg| arg.required)
        .map(|arg| arg.name.as_str())
        .collect();
    let usage = if required_args.is_empty() {
        format!("Usage: {command_name}")
    } else {
        format!(
            "Usage: {command_name} {}",
            required_args
                .iter()
                .map(|name| format!("--{name} <value>"))
                .collect::<Vec<_>>()
                .join(" ")
        )
    };

    for arg in spec.arguments.iter().filter(|arg| arg.required) {
        let shell_var = shell_var_name(&arg.name);
        script.push_str(&format!(
            "if [[ -z \"${{{shell_var}}}\" ]]; then\n  if [[ -t 0 && -t 1 ]] || [[ -n \"${{CLANK_PROMPT_USER_TEST_INPUT:-}}\" ]]; then\n    {shell_var}=\"$(prompt-user \"Enter {name}:\")\"\n  else\n    echo \"missing required arguments: {name}\" >&2\n    echo \"{usage}\" >&2\n    exit 2\n  fi\nfi\n",
            name = arg.name,
            usage = usage
        ));
    }
    script.push('\n');

    for arg in &spec.arguments {
        let shell_var = shell_var_name(&arg.name);
        script.push_str(&format!("ARG_VALUES[\"{}\"]=\"${shell_var}\"\n", arg.name));
    }

    script.push_str("\n# resolve_missing_arguments is a shared runtime policy contract\n");
    script.push_str("resolve_missing_arguments() { :; }\n");
    script.push_str("resolve_missing_arguments\n\n");

    script.push_str("PROMPT_TEMPLATE=$(cat <<'CLANK_PROMPT'\n");
    script.push_str(body);
    if !body.ends_with('\n') {
        script.push('\n');
    }
    script.push_str("CLANK_PROMPT\n)\n\n");

    script.push_str("RENDERED_PROMPT=\"$PROMPT_TEMPLATE\"\n");
    for arg in &spec.arguments {
        let shell_var = shell_var_name(&arg.name);
        script.push_str("RENDERED_PROMPT=\"${RENDERED_PROMPT//\\{\\{");
        script.push_str(&arg.name);
        script.push_str("\\}\\}/${");
        script.push_str(&shell_var);
        script.push_str("}}\"\n");
    }

    script.push_str("\nask \"$RENDERED_PROMPT\"\n");
    script
}

fn shell_var_name(name: &str) -> String {
    let mut var = String::from("ARG_");
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            var.push(ch.to_ascii_uppercase());
        } else {
            var.push('_');
        }
    }
    var
}

fn shell_single_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', "'\"'\"'"))
}
