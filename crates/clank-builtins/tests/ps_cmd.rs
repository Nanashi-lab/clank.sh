use clank_builtins::ps_cmd::{PsMode, parse_mode, render_process_table};
use std::time::Instant;

fn sample_entries() -> Vec<clank_process::ProcessEntry> {
    vec![
        clank_process::ProcessEntry {
            pid: clank_process::Pid(9),
            ppid: clank_process::Pid(1),
            state: clank_process::ProcessState::Pending,
            command: "ask long &".to_string(),
            start_time: Instant::now(),
            exit_code: None,
            kind: clank_process::ProcessKind::Builtin {
                name: "ask".to_string(),
            },
        },
        clank_process::ProcessEntry {
            pid: clank_process::Pid(2),
            ppid: clank_process::Pid(1),
            state: clank_process::ProcessState::Running,
            command: "sleep 1".to_string(),
            start_time: Instant::now(),
            exit_code: None,
            kind: clank_process::ProcessKind::External {
                path: "sleep".to_string(),
            },
        },
    ]
}

#[test]
fn parse_aux_and_ef_modes() {
    assert_eq!(
        parse_mode(&["aux".to_string()]).expect("aux mode"),
        PsMode::Aux
    );
    assert_eq!(
        parse_mode(&["-ef".to_string()]).expect("ef mode"),
        PsMode::Ef
    );
    assert!(parse_mode(&["-x".to_string()]).is_err());
}

#[test]
fn ps_aux_includes_expected_headers_and_pending_state() {
    let lines = render_process_table(&sample_entries(), PsMode::Aux);
    assert_eq!(
        lines[0],
        "USER PID PPID %CPU %MEM VSZ RSS TTY STAT START TIME COMMAND"
    );
    assert!(
        lines.iter().any(|l| l.contains(" P ")),
        "pending state P is visible"
    );
    assert!(lines[1].contains(" 2 1 "), "rows sorted by pid");
    assert!(lines[2].contains(" 9 1 "), "rows sorted by pid");
}

#[test]
fn ps_ef_includes_expected_headers() {
    let lines = render_process_table(&sample_entries(), PsMode::Ef);
    assert_eq!(lines[0], "UID PID PPID C STIME TTY TIME CMD");
    assert!(lines[1].contains("R sleep 1"));
    assert!(lines[2].contains("P ask long &"));
}
