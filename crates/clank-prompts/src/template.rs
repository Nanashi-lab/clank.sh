use crate::spec::PromptArgumentSpec;
use std::collections::BTreeSet;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TemplateValidationError {
    #[error("template variable `{variable}` is not declared in arguments")]
    UndeclaredVariable { variable: String },
}

pub fn extract_template_variables(body: &str) -> BTreeSet<String> {
    let mut vars = BTreeSet::new();
    let mut start = 0;

    while let Some(open_rel) = body[start..].find("{{") {
        let open = start + open_rel;
        let after_open = open + 2;

        if let Some(close_rel) = body[after_open..].find("}}") {
            let close = after_open + close_rel;
            let token = body[after_open..close].trim();
            if !token.is_empty() {
                vars.insert(token.to_string());
            }
            start = close + 2;
        } else {
            break;
        }
    }

    vars
}

pub fn validate_template_variables(
    body: &str,
    arguments: &[PromptArgumentSpec],
) -> Result<(), TemplateValidationError> {
    let declared = arguments
        .iter()
        .map(|arg| arg.name.as_str())
        .collect::<BTreeSet<_>>();

    for variable in extract_template_variables(body) {
        if !declared.contains(variable.as_str()) {
            return Err(TemplateValidationError::UndeclaredVariable { variable });
        }
    }

    Ok(())
}
