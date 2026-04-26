use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::summary::SummaryBlock;

/// A single entry in the transcript.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TranscriptEntry {
    /// A command execution with its output.
    CommandOutput(CommandRecord),
    /// A system message (shell startup, background job notification).
    SystemMessage(SystemRecord),
    /// An AI model response (ready for Phase 7).
    AiResponse(AiRecord),
    /// A compaction summary replacing evicted entries.
    Summary(SummaryBlock),
}

/// Record of a command execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandRecord {
    pub timestamp: DateTime<Utc>,
    pub pid: u32,
    pub cwd: String,
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: u8,
    pub duration: Duration,
}

/// Record of a system-generated message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemRecord {
    pub timestamp: DateTime<Utc>,
    pub message: String,
}

/// Record of an AI model response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRecord {
    pub timestamp: DateTime<Utc>,
    pub model: String,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub response: String,
    pub tool_use: Option<serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construct_command_record() {
        let record = CommandRecord {
            timestamp: Utc::now(),
            pid: 42,
            cwd: "/home/user".to_string(),
            command: "ls -la".to_string(),
            stdout: "file1\nfile2\n".to_string(),
            stderr: String::new(),
            exit_code: 0,
            duration: Duration::from_millis(150),
        };
        assert_eq!(record.pid, 42);
        assert_eq!(record.command, "ls -la");
        assert_eq!(record.exit_code, 0);
    }

    #[test]
    fn construct_system_record() {
        let record = SystemRecord {
            timestamp: Utc::now(),
            message: "Shell started".to_string(),
        };
        assert_eq!(record.message, "Shell started");
    }

    #[test]
    fn construct_ai_record() {
        let record = AiRecord {
            timestamp: Utc::now(),
            model: "claude-3".to_string(),
            input_tokens: 1000,
            output_tokens: 500,
            response: "Hello!".to_string(),
            tool_use: None,
        };
        assert_eq!(record.model, "claude-3");
        assert_eq!(record.input_tokens, 1000);
    }

    #[test]
    fn transcript_entry_variants() {
        let cmd = TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: Utc::now(),
            pid: 1,
            cwd: "/".to_string(),
            command: "echo hi".to_string(),
            stdout: "hi\n".to_string(),
            stderr: String::new(),
            exit_code: 0,
            duration: Duration::from_millis(10),
        });
        assert!(matches!(cmd, TranscriptEntry::CommandOutput(_)));

        let sys = TranscriptEntry::SystemMessage(SystemRecord {
            timestamp: Utc::now(),
            message: "test".to_string(),
        });
        assert!(matches!(sys, TranscriptEntry::SystemMessage(_)));

        let ai = TranscriptEntry::AiResponse(AiRecord {
            timestamp: Utc::now(),
            model: "test".to_string(),
            input_tokens: 0,
            output_tokens: 0,
            response: "ok".to_string(),
            tool_use: None,
        });
        assert!(matches!(ai, TranscriptEntry::AiResponse(_)));
    }
}
