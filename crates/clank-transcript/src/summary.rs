use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;

/// A compaction summary block replacing evicted entries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryBlock {
    pub commands_summarized: usize,
    pub time_start: DateTime<Utc>,
    pub time_end: DateTime<Utc>,
    pub command_list: Vec<String>,
}

impl SummaryBlock {
    /// Create a summary from evicted transcript entries.
    ///
    /// Extracts command strings and time ranges from CommandOutput entries.
    /// When evicted entries include existing SummaryBlocks, merges their
    /// command_list and adjusts the time range.
    pub fn from_evicted(entries: &[crate::entry::TranscriptEntry]) -> SummaryBlock {
        use crate::entry::TranscriptEntry;

        let mut command_list = Vec::new();
        let mut commands_summarized: usize = 0;
        let mut time_start: Option<DateTime<Utc>> = None;
        let mut time_end: Option<DateTime<Utc>> = None;

        for entry in entries {
            match entry {
                TranscriptEntry::CommandOutput(rec) => {
                    command_list.push(rec.command.clone());
                    commands_summarized += 1;
                    let ts = rec.timestamp;
                    time_start = Some(time_start.map_or(ts, |s: DateTime<Utc>| s.min(ts)));
                    time_end = Some(time_end.map_or(ts, |e: DateTime<Utc>| e.max(ts)));
                }
                TranscriptEntry::Summary(block) => {
                    command_list.extend(block.command_list.clone());
                    commands_summarized += block.commands_summarized;
                    time_start = Some(
                        time_start
                            .map_or(block.time_start, |s: DateTime<Utc>| s.min(block.time_start)),
                    );
                    time_end = Some(
                        time_end.map_or(block.time_end, |e: DateTime<Utc>| e.max(block.time_end)),
                    );
                }
                TranscriptEntry::SystemMessage(rec) => {
                    let ts = rec.timestamp;
                    time_start = Some(time_start.map_or(ts, |s: DateTime<Utc>| s.min(ts)));
                    time_end = Some(time_end.map_or(ts, |e: DateTime<Utc>| e.max(ts)));
                }
                TranscriptEntry::AiResponse(rec) => {
                    let ts = rec.timestamp;
                    time_start = Some(time_start.map_or(ts, |s: DateTime<Utc>| s.min(ts)));
                    time_end = Some(time_end.map_or(ts, |e: DateTime<Utc>| e.max(ts)));
                }
            }
        }

        let now = Utc::now();
        SummaryBlock {
            commands_summarized,
            time_start: time_start.unwrap_or(now),
            time_end: time_end.unwrap_or(now),
            command_list,
        }
    }
}

impl fmt::Display for SummaryBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "--- Summary ({} commands, {}-{}) ---",
            self.commands_summarized,
            self.time_start.format("%H:%M"),
            self.time_end.format("%H:%M"),
        )?;

        let show_count = 10;
        for cmd in self.command_list.iter().take(show_count) {
            write!(f, "\n  {}", cmd)?;
        }
        if self.command_list.len() > show_count {
            write!(f, "\n  ... ({} more)", self.command_list.len() - show_count)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::{CommandRecord, TranscriptEntry};
    use chrono::TimeZone;
    use std::time::Duration;

    fn make_cmd(command: &str, ts: DateTime<Utc>) -> TranscriptEntry {
        TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: ts,
            pid: 1,
            cwd: "/".to_string(),
            command: command.to_string(),
            stdout: String::new(),
            stderr: String::new(),
            exit_code: 0,
            duration: Duration::from_millis(10),
        })
    }

    #[test]
    fn from_evicted_captures_command_count_and_time_range() {
        let t1 = Utc.with_ymd_and_hms(2026, 3, 23, 10, 0, 0).unwrap();
        let t2 = Utc.with_ymd_and_hms(2026, 3, 23, 10, 30, 0).unwrap();
        let entries = vec![make_cmd("ls", t1), make_cmd("pwd", t2)];

        let summary = SummaryBlock::from_evicted(&entries);
        assert_eq!(summary.commands_summarized, 2);
        assert_eq!(summary.time_start, t1);
        assert_eq!(summary.time_end, t2);
        assert_eq!(summary.command_list, vec!["ls", "pwd"]);
    }

    #[test]
    fn display_format_matches_spec() {
        let t1 = Utc.with_ymd_and_hms(2026, 3, 23, 10, 28, 0).unwrap();
        let t2 = Utc.with_ymd_and_hms(2026, 3, 23, 10, 30, 0).unwrap();
        let block = SummaryBlock {
            commands_summarized: 2,
            time_start: t1,
            time_end: t2,
            command_list: vec!["ls".to_string(), "pwd".to_string()],
        };

        let display = format!("{}", block);
        assert!(display.starts_with("--- Summary (2 commands, 10:28-10:30) ---"));
        assert!(display.contains("  ls"));
        assert!(display.contains("  pwd"));
    }

    #[test]
    fn display_truncates_long_command_list() {
        let t1 = Utc.with_ymd_and_hms(2026, 3, 23, 10, 0, 0).unwrap();
        let block = SummaryBlock {
            commands_summarized: 15,
            time_start: t1,
            time_end: t1,
            command_list: (0..15).map(|i| format!("cmd{}", i)).collect(),
        };

        let display = format!("{}", block);
        assert!(display.contains("cmd0"));
        assert!(display.contains("cmd9"));
        assert!(display.contains("... (5 more)"));
        assert!(!display.contains("cmd10"));
    }

    #[test]
    fn from_evicted_merges_existing_summary_blocks() {
        let t1 = Utc.with_ymd_and_hms(2026, 3, 23, 9, 0, 0).unwrap();
        let t2 = Utc.with_ymd_and_hms(2026, 3, 23, 9, 30, 0).unwrap();
        let t3 = Utc.with_ymd_and_hms(2026, 3, 23, 10, 0, 0).unwrap();

        let existing_summary = TranscriptEntry::Summary(SummaryBlock {
            commands_summarized: 5,
            time_start: t1,
            time_end: t2,
            command_list: vec!["old1".to_string(), "old2".to_string()],
        });

        let entries = vec![existing_summary, make_cmd("new_cmd", t3)];

        let summary = SummaryBlock::from_evicted(&entries);
        assert_eq!(summary.commands_summarized, 6); // 5 from old + 1 new
        assert_eq!(summary.time_start, t1);
        assert_eq!(summary.time_end, t3);
        assert_eq!(summary.command_list.len(), 3); // old1, old2, new_cmd
    }
}
