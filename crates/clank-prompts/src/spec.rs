use crate::template::{TemplateValidationError, validate_template_variables};
use serde::{Deserialize, Serialize};
use serde_yaml::{Mapping, Value};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptSpec {
    pub name: String,
    pub description: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub arguments: Vec<PromptArgumentSpec>,
}

impl PromptSpec {
    pub fn validate(&self, body: &str) -> Result<(), PromptSpecError> {
        validate_template_variables(body, &self.arguments)
            .map_err(PromptSpecError::TemplateValidation)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptArgumentSpec {
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub required: bool,
    pub default: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPrompt {
    pub spec: PromptSpec,
    pub body: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PromptSpecError {
    #[error("frontmatter must be a YAML mapping")]
    InvalidFrontmatterShape,

    #[error("invalid YAML frontmatter: {0}")]
    InvalidFrontmatterYaml(String),

    #[error("unknown top-level frontmatter key `{key}`")]
    UnknownTopLevelKey { key: String },

    #[error("missing required frontmatter field `name`")]
    MissingRequiredName,

    #[error("field `{field}` must be a string")]
    InvalidStringFieldType { field: &'static str },

    #[error("field `arguments` must be a list")]
    InvalidArgumentsType,

    #[error("argument entry at index {index} must be a mapping")]
    InvalidArgumentEntryType { index: usize },

    #[error("argument at index {index} has unknown key `{key}`")]
    UnknownArgumentKey { index: usize, key: String },

    #[error("argument at index {index} is missing required field `name`")]
    MissingArgumentName { index: usize },

    #[error("argument `{argument}` field `{field}` has invalid type")]
    InvalidArgumentFieldType {
        argument: String,
        field: &'static str,
    },

    #[error("argument `{argument}` default must be a string")]
    InvalidArgumentDefaultType { argument: String },

    #[error("template validation failed: {0}")]
    TemplateValidation(#[from] TemplateValidationError),
}

pub fn parse_prompt_markdown(markdown: &str) -> Result<ParsedPrompt, PromptSpecError> {
    let (frontmatter, body) = split_frontmatter(markdown)?;
    let spec = parse_frontmatter(frontmatter)?;
    spec.validate(body)?;

    Ok(ParsedPrompt {
        spec,
        body: body.to_string(),
    })
}

fn split_frontmatter(markdown: &str) -> Result<(Option<&str>, &str), PromptSpecError> {
    if !markdown.starts_with("---\n") {
        return Ok((None, markdown));
    }

    let remainder = &markdown[4..];
    if let Some(end) = remainder.find("\n---\n") {
        let frontmatter = &remainder[..end];
        let body_start = end + 5;
        let body = &remainder[body_start..];
        return Ok((Some(frontmatter), body));
    }

    // Also allow terminal closing marker with no trailing newline.
    if let Some(frontmatter) = remainder.strip_suffix("\n---") {
        return Ok((Some(frontmatter), ""));
    }

    Err(PromptSpecError::InvalidFrontmatterYaml(
        "missing closing frontmatter delimiter".to_string(),
    ))
}

fn parse_frontmatter(frontmatter: Option<&str>) -> Result<PromptSpec, PromptSpecError> {
    let Some(frontmatter) = frontmatter else {
        return Ok(PromptSpec {
            name: String::new(),
            description: None,
            model: None,
            arguments: Vec::new(),
        });
    };

    let frontmatter_value = if frontmatter.trim().is_empty() {
        Value::Mapping(Mapping::new())
    } else {
        serde_yaml::from_str::<Value>(frontmatter)
            .map_err(|err| PromptSpecError::InvalidFrontmatterYaml(err.to_string()))?
    };

    parse_frontmatter_value(frontmatter_value)
}

fn parse_frontmatter_value(value: Value) -> Result<PromptSpec, PromptSpecError> {
    let mapping = value
        .as_mapping()
        .ok_or(PromptSpecError::InvalidFrontmatterShape)?;

    for key in mapping.keys() {
        let key_str = key
            .as_str()
            .ok_or(PromptSpecError::InvalidFrontmatterShape)?;
        if !matches!(key_str, "name" | "description" | "model" | "arguments") {
            return Err(PromptSpecError::UnknownTopLevelKey {
                key: key_str.to_string(),
            });
        }
    }

    let name = mapping
        .get("name")
        .and_then(Value::as_str)
        .ok_or(PromptSpecError::MissingRequiredName)?
        .trim()
        .to_string();

    let description = parse_optional_string(mapping, "description")?;
    let model = parse_optional_string(mapping, "model")?;
    let arguments = parse_arguments(mapping)?;

    Ok(PromptSpec {
        name,
        description,
        model,
        arguments,
    })
}

fn parse_optional_string(
    mapping: &Mapping,
    field: &'static str,
) -> Result<Option<String>, PromptSpecError> {
    match mapping.get(field) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(PromptSpecError::InvalidStringFieldType { field }),
    }
}

fn parse_arguments(mapping: &Mapping) -> Result<Vec<PromptArgumentSpec>, PromptSpecError> {
    let Some(raw_arguments) = mapping.get("arguments") else {
        return Ok(Vec::new());
    };

    let sequence = raw_arguments
        .as_sequence()
        .ok_or(PromptSpecError::InvalidArgumentsType)?;

    let mut arguments = Vec::with_capacity(sequence.len());

    for (index, entry) in sequence.iter().enumerate() {
        let arg_mapping = entry
            .as_mapping()
            .ok_or(PromptSpecError::InvalidArgumentEntryType { index })?;

        for key in arg_mapping.keys() {
            let key_str = key
                .as_str()
                .ok_or(PromptSpecError::InvalidArgumentEntryType { index })?;
            if !matches!(key_str, "name" | "description" | "required" | "default") {
                return Err(PromptSpecError::UnknownArgumentKey {
                    index,
                    key: key_str.to_string(),
                });
            }
        }

        let name = arg_mapping
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or(PromptSpecError::MissingArgumentName { index })?
            .to_string();

        let description = match arg_mapping.get("description") {
            None => None,
            Some(Value::String(value)) => Some(value.clone()),
            Some(_) => {
                return Err(PromptSpecError::InvalidArgumentFieldType {
                    argument: name.clone(),
                    field: "description",
                });
            }
        };

        let required = match arg_mapping.get("required") {
            None => false,
            Some(Value::Bool(value)) => *value,
            Some(_) => {
                return Err(PromptSpecError::InvalidArgumentFieldType {
                    argument: name.clone(),
                    field: "required",
                });
            }
        };

        let default = match arg_mapping.get("default") {
            None => None,
            Some(Value::String(value)) => Some(value.clone()),
            Some(_) => {
                return Err(PromptSpecError::InvalidArgumentDefaultType {
                    argument: name.clone(),
                });
            }
        };

        arguments.push(PromptArgumentSpec {
            name,
            description,
            required,
            default,
        });
    }

    Ok(arguments)
}
