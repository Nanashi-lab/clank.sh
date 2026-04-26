use clank_prompts::{
    MissingArgumentsFailure, MissingArgumentsMode, PromptArgumentSpec,
    ResolveMissingArgumentsError, resolve_missing_arguments,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

fn arg(name: &str, required: bool, default: Option<&str>) -> PromptArgumentSpec {
    PromptArgumentSpec {
        name: name.to_string(),
        description: None,
        required,
        default: default.map(str::to_string),
    }
}

#[test]
fn interactive_mode_prompts_for_each_missing_required_argument_once() {
    let declared = vec![
        arg("topic", true, None),
        arg("audience", true, None),
        arg("tone", false, Some("neutral")),
    ];
    let provided = BTreeMap::new();

    let prompted = Rc::new(RefCell::new(Vec::<String>::new()));
    let prompted_capture = Rc::clone(&prompted);

    let resolved = resolve_missing_arguments(
        "plan-review",
        &declared,
        &provided,
        MissingArgumentsMode::Interactive,
        |argument| {
            prompted_capture.borrow_mut().push(argument.name.clone());
            Ok(format!("value-for-{}", argument.name))
        },
    )
    .expect("interactive resolution should succeed");

    assert_eq!(
        prompted.borrow().as_slice(),
        ["topic", "audience"],
        "resolver should prompt each missing required argument exactly once"
    );
    assert_eq!(
        resolved.get("topic").map(String::as_str),
        Some("value-for-topic")
    );
    assert_eq!(
        resolved.get("audience").map(String::as_str),
        Some("value-for-audience")
    );
    assert_eq!(resolved.get("tone").map(String::as_str), Some("neutral"));
}

#[test]
fn non_interactive_mode_returns_exit_code_2_with_usage_and_missing_flags() {
    let declared = vec![arg("topic", true, None), arg("audience", true, None)];
    let provided = BTreeMap::new();

    let err = resolve_missing_arguments(
        "plan-review",
        &declared,
        &provided,
        MissingArgumentsMode::NonInteractive,
        |_argument| Ok("unused".to_string()),
    )
    .expect_err("non-interactive missing arguments must fail");

    let ResolveMissingArgumentsError::MissingRequired(MissingArgumentsFailure {
        exit_code,
        usage,
        missing,
    }) = err
    else {
        panic!("expected MissingRequired failure");
    };

    assert_eq!(exit_code, 2);
    assert!(
        usage.contains("plan-review"),
        "usage should include command name"
    );
    assert!(
        usage.contains("--topic"),
        "usage should include required --topic flag"
    );
    assert!(
        usage.contains("--audience"),
        "usage should include required --audience flag"
    );
    assert_eq!(missing, vec!["topic".to_string(), "audience".to_string()]);
}

#[test]
fn defaults_are_applied_without_prompt_interaction() {
    let declared = vec![arg("topic", true, Some("roadmap"))];
    let provided = BTreeMap::new();

    let prompt_count = Rc::new(RefCell::new(0usize));
    let prompt_count_capture = Rc::clone(&prompt_count);

    let resolved = resolve_missing_arguments(
        "plan-review",
        &declared,
        &provided,
        MissingArgumentsMode::Interactive,
        |_argument| {
            *prompt_count_capture.borrow_mut() += 1;
            Ok("interactive-value".to_string())
        },
    )
    .expect("defaults should avoid prompting");

    assert_eq!(
        *prompt_count.borrow(),
        0,
        "defaulted args should not prompt"
    );
    assert_eq!(resolved.get("topic").map(String::as_str), Some("roadmap"));
}
