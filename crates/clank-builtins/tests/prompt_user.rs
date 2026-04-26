use clap::Parser;

use clank_builtins::prompt_user_cmd::PromptUserCommand;

#[test]
fn parse_prompt_user_with_choices() {
    let parsed =
        PromptUserCommand::try_parse_from(["prompt-user", "--choices", "red,green", "Pick"])
            .expect("expected --choices to parse");

    assert_eq!(
        parsed.resolved_choices(),
        Some(vec!["red".to_string(), "green".to_string()])
    );
}

#[test]
fn parse_prompt_user_confirm_flag() {
    let parsed = PromptUserCommand::try_parse_from(["prompt-user", "--confirm", "Delete?"])
        .expect("expected --confirm to parse");

    assert_eq!(
        parsed.resolved_choices(),
        Some(vec!["yes".to_string(), "no".to_string()])
    );
}

#[test]
fn parse_prompt_user_requires_prompt_text() {
    let parsed = PromptUserCommand::try_parse_from(["prompt-user"]);
    assert!(
        parsed.is_err(),
        "expected prompt-user with no prompt text to fail"
    );
}

#[test]
fn prompt_user_prefers_stdin_markdown_when_provided() {
    let parsed = PromptUserCommand::try_parse_from(["prompt-user", "Fallback prompt"])
        .expect("expected prompt-user parse");

    let prompt = parsed.prompt_text_for_display(Some("## Piped heading\n\n* item"));
    assert!(
        prompt.contains("Piped heading"),
        "expected stdin markdown to be preferred, got: {prompt}"
    );
    assert!(
        !prompt.contains("Fallback prompt"),
        "expected argv prompt to be ignored when stdin markdown is present"
    );
}
