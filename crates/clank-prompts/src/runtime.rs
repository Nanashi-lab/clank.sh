use crate::PromptArgumentSpec;
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingArgumentsMode {
    Interactive,
    NonInteractive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingArgumentsFailure {
    pub exit_code: u8,
    pub usage: String,
    pub missing: Vec<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ResolveMissingArgumentsError {
    #[error("missing required arguments: {0:?}")]
    MissingRequired(MissingArgumentsFailure),

    #[error("failed to collect required argument `{argument}`: {message}")]
    PromptFailed { argument: String, message: String },
}

pub fn resolve_missing_arguments<F>(
    command_name: &str,
    declared: &[PromptArgumentSpec],
    provided: &BTreeMap<String, String>,
    mode: MissingArgumentsMode,
    mut prompt_missing: F,
) -> Result<BTreeMap<String, String>, ResolveMissingArgumentsError>
where
    F: FnMut(&PromptArgumentSpec) -> Result<String, String>,
{
    let mut resolved = BTreeMap::new();

    for arg in declared {
        if let Some(value) = provided.get(&arg.name) {
            resolved.insert(arg.name.clone(), value.clone());
            continue;
        }

        if let Some(default) = &arg.default {
            resolved.insert(arg.name.clone(), default.clone());
        }
    }

    let missing_required: Vec<&PromptArgumentSpec> = declared
        .iter()
        .filter(|arg| arg.required && !resolved.contains_key(&arg.name))
        .collect();

    if missing_required.is_empty() {
        return Ok(resolved);
    }

    match mode {
        MissingArgumentsMode::NonInteractive => Err(ResolveMissingArgumentsError::MissingRequired(
            MissingArgumentsFailure {
                exit_code: 2,
                usage: usage_for(command_name, declared),
                missing: missing_required
                    .iter()
                    .map(|arg| arg.name.clone())
                    .collect(),
            },
        )),
        MissingArgumentsMode::Interactive => {
            for arg in missing_required {
                let value = prompt_missing(arg).map_err(|message| {
                    ResolveMissingArgumentsError::PromptFailed {
                        argument: arg.name.clone(),
                        message,
                    }
                })?;
                resolved.insert(arg.name.clone(), value);
            }

            Ok(resolved)
        }
    }
}

fn usage_for(command_name: &str, declared: &[PromptArgumentSpec]) -> String {
    let required_flags: Vec<String> = declared
        .iter()
        .filter(|arg| arg.required)
        .map(|arg| format!("--{} <value>", arg.name))
        .collect();

    if required_flags.is_empty() {
        format!("Usage: {command_name}")
    } else {
        format!("Usage: {command_name} {}", required_flags.join(" "))
    }
}
