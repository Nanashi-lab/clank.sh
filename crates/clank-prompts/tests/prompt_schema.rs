use clank_prompts::{PromptSpecError, TemplateValidationError, parse_prompt_markdown};

#[test]
fn markdown_without_frontmatter_parses_with_empty_name() {
    let markdown = "Hello from plain markdown\n";

    let parsed = parse_prompt_markdown(markdown).expect("no-frontmatter markdown should parse");
    assert_eq!(parsed.spec.name, "");
    assert!(parsed.spec.description.is_none());
    assert!(parsed.spec.model.is_none());
    assert!(parsed.spec.arguments.is_empty());
    assert_eq!(parsed.body, "Hello from plain markdown\n");
}

#[test]
fn unknown_top_level_keys_fail_parsing() {
    let markdown = r#"---
name: demo
unknown_key: nope
---

Hello
"#;

    let err = parse_prompt_markdown(markdown).expect_err("unknown key should fail");
    assert_eq!(
        err,
        PromptSpecError::UnknownTopLevelKey {
            key: "unknown_key".to_string()
        }
    );
}

#[test]
fn name_only_frontmatter_is_valid() {
    let markdown = r#"---
name: greet-user
---

Hello there
"#;

    let parsed = parse_prompt_markdown(markdown).expect("name-only frontmatter should parse");
    assert_eq!(parsed.spec.name, "greet-user");
    assert!(parsed.spec.description.is_none());
    assert!(parsed.spec.model.is_none());
    assert!(parsed.spec.arguments.is_empty());
}

#[test]
fn undeclared_template_variable_fails_validation() {
    let markdown = r#"---
name: greet-user
arguments:
  - name: user
    required: true
---

Hello {{missing}}
"#;

    let err = parse_prompt_markdown(markdown).expect_err("undeclared token should fail");
    assert_eq!(
        err,
        PromptSpecError::TemplateValidation(TemplateValidationError::UndeclaredVariable {
            variable: "missing".to_string()
        })
    );
}

#[test]
fn argument_defaults_must_be_strings() {
    let markdown = r#"---
name: greet-user
arguments:
  - name: user
    default: 42
---

Hello {{user}}
"#;

    let err = parse_prompt_markdown(markdown).expect_err("non-string default should fail");
    assert_eq!(
        err,
        PromptSpecError::InvalidArgumentDefaultType {
            argument: "user".to_string()
        }
    );
}

#[test]
fn missing_name_field_returns_explicit_error_variant() {
    let markdown = r#"---
description: no-name
---

Hello
"#;

    let err = parse_prompt_markdown(markdown).expect_err("missing name should fail");
    assert_eq!(err, PromptSpecError::MissingRequiredName);
}
