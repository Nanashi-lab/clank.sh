use std::collections::VecDeque;
use std::fmt;

use crate::entry::TranscriptEntry;

impl fmt::Display for TranscriptEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TranscriptEntry::CommandOutput(rec) => {
                write!(
                    f,
                    "$ {} [{}] PID:{} {}",
                    rec.command,
                    rec.timestamp.format("%Y-%m-%dT%H:%M:%SZ"),
                    rec.pid,
                    rec.cwd,
                )?;
                for line in rec.stdout.lines() {
                    write!(f, "\n  {}", line)?;
                }
                for line in rec.stderr.lines() {
                    write!(f, "\n! {}", line)?;
                }
                Ok(())
            }
            TranscriptEntry::SystemMessage(rec) => {
                write!(f, "[system] {}", rec.message)
            }
            TranscriptEntry::AiResponse(rec) => {
                write!(f, "[ai:{}] {}", rec.model, rec.response)
            }
            TranscriptEntry::Summary(block) => {
                write!(f, "{}", block)
            }
        }
    }
}

/// Format the full transcript for `context show` output.
pub fn format_transcript(entries: &VecDeque<TranscriptEntry>) -> String {
    let mut parts = Vec::new();
    for entry in entries {
        parts.push(format!("{}", entry));
    }
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::{AiRecord, CommandRecord, SystemRecord};
    use chrono::{TimeZone, Utc};
    use std::time::Duration;

    #[test]
    fn command_output_display_format() {
        let ts = Utc.with_ymd_and_hms(2026, 3, 23, 10, 28, 15).unwrap();
        let entry = TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: ts,
            pid: 5,
            cwd: "~/code".to_string(),
            command: "echo hello".to_string(),
            stdout: "hello".to_string(),
            stderr: String::new(),
            exit_code: 0,
            duration: Duration::from_millis(10),
        });

        let display = format!("{}", entry);
        assert_eq!(
            display,
            "$ echo hello [2026-03-23T10:28:15Z] PID:5 ~/code\n  hello"
        );
    }

    #[test]
    fn command_output_with_stderr() {
        let ts = Utc.with_ymd_and_hms(2026, 3, 23, 10, 28, 15).unwrap();
        let entry = TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: ts,
            pid: 6,
            cwd: "~/code".to_string(),
            command: "cat missing".to_string(),
            stdout: String::new(),
            stderr: "No such file".to_string(),
            exit_code: 1,
            duration: Duration::from_millis(10),
        });

        let display = format!("{}", entry);
        assert!(display.contains("! No such file"));
    }

    #[test]
    fn system_message_display() {
        let entry = TranscriptEntry::SystemMessage(SystemRecord {
            timestamp: Utc::now(),
            message: "Shell started".to_string(),
        });
        assert_eq!(format!("{}", entry), "[system] Shell started");
    }

    #[test]
    fn ai_response_display() {
        let entry = TranscriptEntry::AiResponse(AiRecord {
            timestamp: Utc::now(),
            model: "claude-3".to_string(),
            input_tokens: 100,
            output_tokens: 50,
            response: "I can help with that.".to_string(),
            tool_use: None,
        });
        assert_eq!(format!("{}", entry), "[ai:claude-3] I can help with that.");
    }

    #[test]
    fn context_show_format_multiline_stdout() {
        let ts = Utc.with_ymd_and_hms(2026, 3, 23, 10, 28, 18).unwrap();
        let entry = TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: ts,
            pid: 6,
            cwd: "~/code".to_string(),
            command: "ls /tmp".to_string(),
            stdout: "file1.txt\nfile2.txt".to_string(),
            stderr: String::new(),
            exit_code: 0,
            duration: Duration::from_millis(10),
        });

        let display = format!("{}", entry);
        assert!(display.contains("$ ls /tmp [2026-03-23T10:28:18Z] PID:6 ~/code"));
        assert!(display.contains("  file1.txt"));
        assert!(display.contains("  file2.txt"));
    }

    #[test]
    fn format_transcript_joins_entries() {
        let entries: VecDeque<TranscriptEntry> = VecDeque::from(vec![
            TranscriptEntry::SystemMessage(SystemRecord {
                timestamp: Utc::now(),
                message: "started".to_string(),
            }),
            TranscriptEntry::CommandOutput(CommandRecord {
                timestamp: Utc::now(),
                pid: 1,
                cwd: "/".to_string(),
                command: "ls".to_string(),
                stdout: "a\nb".to_string(),
                stderr: String::new(),
                exit_code: 0,
                duration: Duration::from_millis(10),
            }),
        ]);

        let output = format_transcript(&entries);
        assert!(output.contains("[system] started"));
        assert!(output.contains("$ ls"));
        // Entries separated by double newline
        assert!(output.contains("\n\n"));
    }
}
