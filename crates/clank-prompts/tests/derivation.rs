use clank_prompts::{
    PromptArgumentSpec, PromptDerivationError, PromptSpec, derive_prompt_artifact,
    ensure_command_name_available, normalize_command_name,
};
use std::collections::BTreeSet;
use std::path::Path;

fn base_spec(name: &str) -> PromptSpec {
    PromptSpec {
        name: name.to_string(),
        description: None,
        model: None,
        arguments: Vec::new(),
    }
}

#[test]
fn prompt_without_arguments_derives_shebang_artifact() {
    let spec = base_spec("summarize-session");

    let artifact = derive_prompt_artifact(
        &spec,
        "Summarize this transcript.",
        Path::new("session.md"),
        &BTreeSet::new(),
    )
    .expect("derivation should succeed");

    assert!(
        artifact.content.starts_with("#!/usr/bin/env ask"),
        "non-parameterized artifact should be shebang-based"
    );
}

#[test]
fn prompt_with_arguments_derives_script_with_explicit_branches_per_argument() {
    let mut spec = base_spec("plan-review");
    spec.arguments = vec![
        PromptArgumentSpec {
            name: "topic".to_string(),
            description: None,
            required: true,
            default: None,
        },
        PromptArgumentSpec {
            name: "audience".to_string(),
            description: None,
            required: false,
            default: Some("team".to_string()),
        },
    ];

    let artifact = derive_prompt_artifact(
        &spec,
        "Review {{topic}} for {{audience}}.",
        Path::new("plan-review.md"),
        &BTreeSet::new(),
    )
    .expect("derivation should succeed");

    assert!(
        artifact.content.contains("--topic"),
        "derived script should parse --topic explicitly"
    );
    assert!(
        artifact.content.contains("--audience"),
        "derived script should parse --audience explicitly"
    );
}

#[test]
fn command_name_is_kebab_cased_and_collisions_surface_as_typed_error() {
    let normalized =
        normalize_command_name("Plan Review Utility").expect("normalize should succeed");
    assert_eq!(normalized, "plan-review-utility");

    let mut taken = BTreeSet::new();
    taken.insert("plan-review-utility".to_string());
    let err =
        ensure_command_name_available(&normalized, &taken).expect_err("collision should fail");
    assert_eq!(
        err,
        PromptDerivationError::CommandNameCollision {
            command_name: "plan-review-utility".to_string()
        }
    );
}
