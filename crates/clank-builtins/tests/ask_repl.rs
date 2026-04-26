use clank_builtins::ask_cmd::{AskCommand, AskSubcommand, repl_test_event_from_line};
use clap::Parser;

#[test]
fn parse_ask_repl_subcommand() {
    let cmd = AskCommand::try_parse_from(["ask", "repl"]).expect("ask repl should parse");

    assert!(
        matches!(cmd.subcommand, Some(AskSubcommand::Repl { .. })),
        "expected repl subcommand variant"
    );
}

#[test]
fn parse_ask_repl_fresh_and_inherit_flags() {
    let fresh = AskCommand::try_parse_from(["ask", "repl", "--fresh"])
        .expect("ask repl --fresh should parse");
    assert!(matches!(
        fresh.subcommand,
        Some(AskSubcommand::Repl {
            fresh: true,
            inherit: false,
            model: None,
        })
    ));

    let inherit = AskCommand::try_parse_from(["ask", "repl", "--inherit"])
        .expect("ask repl --inherit should parse");
    assert!(matches!(
        inherit.subcommand,
        Some(AskSubcommand::Repl {
            fresh: false,
            inherit: true,
            model: None,
        })
    ));
}

#[test]
fn repl_test_hook_parses_ctrl_c_event_lines() {
    assert_eq!(
        repl_test_event_from_line("__CTRL_C__"),
        Some("ctrl-c"),
        "expected ctrl-c hook line to be detected"
    );
    assert_eq!(
        repl_test_event_from_line("normal user input"),
        None,
        "non-hook lines should not trigger test events"
    );
}

#[test]
fn repl_test_hook_parses_provider_response_event_lines() {
    assert_eq!(
        repl_test_event_from_line("__AI_RESPONSE__:provider-response: hello"),
        Some("ai-response"),
        "expected ai-response hook line to be detected"
    );
}
