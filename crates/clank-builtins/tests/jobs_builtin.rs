use clank_builtins::jobs_cmd::{JobSelector, parse_job_selector, resolve_selector, sorted_jobs};
use clap::Parser;
use std::time::Instant;

fn sample_table() -> clank_process::ProcessTable {
    let mut table = clank_process::ProcessTable::new();
    table.insert(clank_process::ProcessEntry {
        pid: clank_process::Pid(2),
        ppid: clank_process::Pid(1),
        state: clank_process::ProcessState::Running,
        command: "sleep 1 &".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: clank_process::ProcessKind::External {
            path: "sleep".to_string(),
        },
    });
    table.insert(clank_process::ProcessEntry {
        pid: clank_process::Pid(3),
        ppid: clank_process::Pid(1),
        state: clank_process::ProcessState::Suspended,
        command: "ask long &".to_string(),
        start_time: Instant::now(),
        exit_code: None,
        kind: clank_process::ProcessKind::Builtin {
            name: "ask".to_string(),
        },
    });
    table
}

#[test]
fn parse_job_spec_percent_forms() {
    assert_eq!(
        parse_job_selector("%1").expect("%1 should parse"),
        JobSelector::JobIndex(1)
    );
    assert_eq!(
        parse_job_selector("%+").expect("%+ should parse"),
        JobSelector::Current
    );
    assert_eq!(
        parse_job_selector("%-").expect("%- should parse"),
        JobSelector::Previous
    );
    assert_eq!(
        parse_job_selector("123").expect("pid should parse"),
        JobSelector::Pid(clank_process::Pid(123))
    );
}

#[test]
fn fg_bg_selector_resolution() {
    let fg = clank_builtins::fg_cmd::FgCommand::try_parse_from(["fg", "%+"]);
    let bg = clank_builtins::bg_cmd::BgCommand::try_parse_from(["bg", "%-"]);
    assert!(fg.is_ok(), "fg should parse %+ selector syntax");
    assert!(bg.is_ok(), "bg should parse %- selector syntax");

    let table = sample_table();
    let jobs = sorted_jobs(&table);
    assert_eq!(jobs.len(), 2, "two jobs should be candidates");
    assert_eq!(
        resolve_selector(&table, JobSelector::Current).expect("%+ should resolve"),
        clank_process::Pid(3)
    );
    assert_eq!(
        resolve_selector(&table, JobSelector::Previous).expect("%- should resolve"),
        clank_process::Pid(2)
    );
    assert_eq!(
        resolve_selector(&table, JobSelector::JobIndex(1)).expect("%1 should resolve"),
        clank_process::Pid(2)
    );
}
