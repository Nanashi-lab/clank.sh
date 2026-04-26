use clank_process::{ExecutionScope, scope_for_command};

#[test]
fn parent_shell_commands() {
    let parent_shell = ["cd", "export", "source", ".", "unset", "exec", "exit"];
    for cmd in parent_shell {
        assert_eq!(
            scope_for_command(cmd),
            ExecutionScope::ParentShell,
            "{cmd} should be ParentShell"
        );
    }
}

#[test]
fn subprocess_commands() {
    let subprocess = [
        "ls",
        "cat",
        "grep",
        "ps",
        "echo",
        "unknown_cmd",
        "clank",
        "curl",
    ];
    for cmd in subprocess {
        assert_eq!(
            scope_for_command(cmd),
            ExecutionScope::Subprocess,
            "{cmd} should be Subprocess"
        );
    }
}

#[test]
fn empty_command_is_subprocess() {
    assert_eq!(scope_for_command(""), ExecutionScope::Subprocess);
}
