use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;
use std::io::Write;

use crate::clank_cmd::ClankError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobSelector {
    JobIndex(usize),
    Current,
    Previous,
    Pid(clank_process::Pid),
}

pub fn parse_job_selector(input: &str) -> Result<JobSelector, String> {
    if let Some(rest) = input.strip_prefix('%') {
        if rest == "+" {
            return Ok(JobSelector::Current);
        }
        if rest == "-" {
            return Ok(JobSelector::Previous);
        }
        let idx: usize = rest
            .parse()
            .map_err(|_| format!("invalid jobspec: {input}"))?;
        if idx == 0 {
            return Err(format!("invalid jobspec: {input}"));
        }
        return Ok(JobSelector::JobIndex(idx));
    }

    let pid: u32 = input
        .parse()
        .map_err(|_| format!("invalid process id: {input}"))?;
    Ok(JobSelector::Pid(clank_process::Pid(pid)))
}

fn is_job_candidate(entry: &clank_process::ProcessEntry) -> bool {
    entry.pid != clank_process::Pid(1) && entry.state != clank_process::ProcessState::Zombie
}

pub fn sorted_jobs(table: &clank_process::ProcessTable) -> Vec<clank_process::ProcessEntry> {
    let mut jobs: Vec<_> = table
        .list()
        .filter(|e| is_job_candidate(e))
        .cloned()
        .collect();
    jobs.sort_by_key(|e| e.pid);
    jobs
}

pub fn resolve_selector(
    table: &clank_process::ProcessTable,
    selector: JobSelector,
) -> Result<clank_process::Pid, String> {
    let jobs = sorted_jobs(table);
    match selector {
        JobSelector::JobIndex(idx) => jobs
            .get(idx - 1)
            .map(|e| e.pid)
            .ok_or_else(|| format!("no such job: %{idx}")),
        JobSelector::Current => jobs
            .last()
            .map(|e| e.pid)
            .ok_or_else(|| "no current job".to_string()),
        JobSelector::Previous => {
            if jobs.len() < 2 {
                return Err("no previous job".to_string());
            }
            Ok(jobs[jobs.len() - 2].pid)
        }
        JobSelector::Pid(pid) => table
            .get(pid)
            .map(|_| pid)
            .ok_or_else(|| format!("({}) - No such process", pid.0)),
    }
}

/// List active jobs as `[n] S command`.
#[derive(Parser, Debug)]
#[command(name = "jobs", disable_help_flag = true)]
pub struct JobsCommand {}

impl ManifestProvider for JobsCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("jobs", "List active jobs");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text =
            "Usage: jobs\n\nLists active background jobs in concise format: [index] state command"
                .to_string();
        m
    }
}

impl builtins::Command for JobsCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        let table = clank_process::process_table();
        let guard = table.read().await;
        let jobs = sorted_jobs(&guard);

        for (i, entry) in jobs.iter().enumerate() {
            writeln!(
                context.stdout(),
                "[{}] {} {}",
                i + 1,
                entry.state.as_char(),
                entry.command
            )?;
        }

        Ok(ExecutionResult::success())
    }
}
