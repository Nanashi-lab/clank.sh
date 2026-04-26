use clank_builtins::{ClankCommand, ClankSubcommand};
use clap::Parser;

#[test]
fn parse_info_subcommand() {
    let cmd = ClankCommand::try_parse_from(["clank", "info"])
        .expect("should parse 'clank info' subcommand");

    assert!(
        matches!(cmd.subcommand, ClankSubcommand::Info),
        "expected Info variant"
    );
}

#[test]
fn parse_unknown_subcommand_fails() {
    let result = ClankCommand::try_parse_from(["clank", "nonexistent"]);
    assert!(result.is_err(), "unknown subcommand should fail to parse");
}
