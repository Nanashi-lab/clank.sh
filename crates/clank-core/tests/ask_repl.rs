#![cfg(not(target_arch = "wasm32"))]

use clank_builtins::ask_cmd::run_repl_with_io;
use clank_transcript::{CommandRecord, Transcript, TranscriptEntry};
use std::time::Duration;

#[test]
fn repl_session_is_isolated() {
    let mut parent = Transcript::new(Default::default());
    parent.append(TranscriptEntry::CommandOutput(CommandRecord {
        timestamp: chrono::Utc::now(),
        pid: 1,
        cwd: "/tmp".to_string(),
        command: "echo before".to_string(),
        stdout: "before".to_string(),
        stderr: String::new(),
        exit_code: 0,
        duration: Duration::from_millis(1),
    }));

    let input = ":new-session\nhello\n:exit\n";
    let mut output = Vec::new();

    run_repl_with_io(input.as_bytes(), &mut output, &mut parent, "sonnet")
        .expect("scripted repl should run");

    let out = String::from_utf8(output).expect("utf8 output");
    assert!(out.contains("===== ask repl session ====="));
    assert!(out.contains("===== end ask repl session ====="));
    assert_eq!(
        out.matches("===== ask repl session =====").count(),
        1,
        "session start delimiter should render once"
    );
    assert!(
        !out.contains("echo before"),
        "new session should clear inherited context"
    );
    assert!(out.contains("hello"));

    let summary_entries = parent
        .entries()
        .iter()
        .filter(|e| matches!(e, TranscriptEntry::Summary(_)))
        .count();
    assert_eq!(
        summary_entries, 1,
        "repl exit should merge exactly one summary entry"
    );
}

#[test]
fn repl_model_command_updates_prompt() {
    let mut parent = Transcript::new(Default::default());
    let input = ":model opus\n:exit\n";
    let mut output = Vec::new();

    run_repl_with_io(input.as_bytes(), &mut output, &mut parent, "sonnet")
        .expect("scripted repl should run");

    let out = String::from_utf8(output).expect("utf8 output");
    assert!(out.contains("[sonnet]> "));
    assert!(out.contains("[claude-opus-4-6]> "));
}

#[test]
fn repl_exit_immediately_renders_single_session_block() {
    let mut parent = Transcript::new(Default::default());
    let input = ":exit\n";
    let mut output = Vec::new();

    run_repl_with_io(input.as_bytes(), &mut output, &mut parent, "sonnet")
        .expect("scripted repl should run");

    let out = String::from_utf8(output).expect("utf8 output");
    assert_eq!(
        out.matches("===== ask repl session =====").count(),
        1,
        "session block should not duplicate start delimiter"
    );
    assert_eq!(
        out.matches("===== end ask repl session =====").count(),
        1,
        "session block should include exactly one end delimiter"
    );
}

#[test]
fn repl_executes_ai_turns() {
    let mut parent = Transcript::new(Default::default());
    let input = "__AI_RESPONSE__:provider-response: hello from user\nhello from user\n:exit\n";
    let mut output = Vec::new();

    run_repl_with_io(input.as_bytes(), &mut output, &mut parent, "sonnet")
        .expect("scripted repl should run");

    let out = String::from_utf8(output).expect("utf8 output");
    assert!(
        out.contains("[assistant] provider-response: hello from user"),
        "expected REPL output to include provider-derived assistant text, got: {out}"
    );
    assert!(
        !out.contains("[assistant] (sonnet) hello from user"),
        "synthetic REPL placeholder output must not be used, got: {out}"
    );
    assert!(
        out.contains("===== ask repl session =====")
            && out.contains("===== end ask repl session ====="),
        "turn output must still be present in the rendered session block"
    );

    let summary_entries = parent
        .entries()
        .iter()
        .filter(|e| matches!(e, TranscriptEntry::Summary(_)))
        .count();
    assert_eq!(
        summary_entries, 1,
        "repl exit should still merge exactly one summary entry"
    );
}

#[test]
fn repl_ctrl_c_first_cancels_second_exits() {
    let mut parent = Transcript::new(Default::default());
    let input = "hello\n__CTRL_C__\n__CTRL_C__\nafter-second-ctrl-c\n";
    let mut output = Vec::new();

    run_repl_with_io(input.as_bytes(), &mut output, &mut parent, "sonnet")
        .expect("scripted repl should run");

    let out = String::from_utf8(output).expect("utf8 output");
    assert!(
        out.contains("cancelled current turn"),
        "expected first ctrl-c to cancel turn with feedback, got: {out}"
    );
    assert!(
        !out.contains("after-second-ctrl-c"),
        "expected second ctrl-c to exit before later input was processed"
    );
}
