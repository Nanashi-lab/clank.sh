use std::collections::{HashSet, VecDeque};

use chrono::{DateTime, Utc};

use crate::entry::TranscriptEntry;
use crate::filter::{NoOpFilter, RedactionFilter};
use crate::summary::SummaryBlock;

/// Configuration for the transcript buffer.
#[derive(Debug, Clone)]
pub struct TranscriptConfig {
    pub token_budget: usize,
}

impl Default for TranscriptConfig {
    fn default() -> Self {
        Self {
            token_budget: 100_000,
        }
    }
}

/// Statistics about the transcript contents (non-mutating).
#[derive(Debug, Clone)]
pub struct TranscriptStats {
    pub entry_count: usize,
    pub time_span: Option<(DateTime<Utc>, DateTime<Utc>)>,
    pub unique_commands: HashSet<String>,
    pub error_count: usize,
    pub last_5_commands: Vec<String>,
}

/// The sliding-window transcript buffer with token-budget compaction.
pub struct Transcript {
    entries: VecDeque<TranscriptEntry>,
    token_budget: usize,
    filter: Box<dyn RedactionFilter>,
}

impl Transcript {
    /// Create a new transcript with the given configuration.
    pub fn new(config: TranscriptConfig) -> Self {
        Self {
            entries: VecDeque::new(),
            token_budget: config.token_budget,
            filter: Box::new(NoOpFilter),
        }
    }

    /// Append an entry to the transcript.
    ///
    /// The redaction filter is applied to all text fields before insertion.
    /// After insertion, compaction is triggered if the token budget is exceeded.
    pub fn append(&mut self, entry: TranscriptEntry) {
        let filtered = self.apply_filter(entry);
        self.entries.push_back(filtered);
        self.compact_if_needed();
    }

    /// Apply the redaction filter to text fields of an entry.
    fn apply_filter(&self, entry: TranscriptEntry) -> TranscriptEntry {
        match entry {
            TranscriptEntry::CommandOutput(mut rec) => {
                rec.command = self.filter.filter(&rec.command);
                rec.stdout = self.filter.filter(&rec.stdout);
                rec.stderr = self.filter.filter(&rec.stderr);
                TranscriptEntry::CommandOutput(rec)
            }
            TranscriptEntry::SystemMessage(mut rec) => {
                rec.message = self.filter.filter(&rec.message);
                TranscriptEntry::SystemMessage(rec)
            }
            TranscriptEntry::AiResponse(mut rec) => {
                rec.response = self.filter.filter(&rec.response);
                TranscriptEntry::AiResponse(rec)
            }
            TranscriptEntry::Summary(_) => entry, // summaries are already filtered
        }
    }

    /// Compact the transcript if the token budget is exceeded.
    ///
    /// Evicts oldest entries (never the last entry) and replaces them
    /// with a SummaryBlock. Recomputes total tokens from scratch each time.
    fn compact_if_needed(&mut self) {
        if self.total_tokens() <= self.token_budget {
            return;
        }

        let mut evicted = Vec::new();
        // Never evict the most recent entry
        while self.entries.len() > 1 && self.total_tokens() > self.token_budget {
            if let Some(entry) = self.entries.pop_front() {
                evicted.push(entry);
            }
        }

        if !evicted.is_empty() {
            let summary = SummaryBlock::from_evicted(&evicted);
            self.entries.push_front(TranscriptEntry::Summary(summary));
        }
    }

    /// Estimate token count for a text string (~4 chars per token).
    pub fn estimate_tokens(text: &str) -> usize {
        text.len().div_ceil(4)
    }

    /// Calculate token count for a single entry.
    pub fn entry_tokens(entry: &TranscriptEntry) -> usize {
        match entry {
            TranscriptEntry::CommandOutput(rec) => {
                Self::estimate_tokens(&rec.command)
                    + Self::estimate_tokens(&rec.stdout)
                    + Self::estimate_tokens(&rec.stderr)
                    + 20 // metadata overhead
            }
            TranscriptEntry::SystemMessage(rec) => Self::estimate_tokens(&rec.message) + 20,
            TranscriptEntry::AiResponse(rec) => Self::estimate_tokens(&rec.response) + 20,
            TranscriptEntry::Summary(block) => {
                block
                    .command_list
                    .iter()
                    .map(|c| Self::estimate_tokens(c))
                    .sum::<usize>()
                    + 20
            }
        }
    }

    /// Calculate the total token count of all entries.
    pub fn total_tokens(&self) -> usize {
        self.entries.iter().map(Self::entry_tokens).sum()
    }

    /// Remove all entries from the transcript.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Remove the oldest N entries from the transcript.
    pub fn trim(&mut self, n: usize) {
        let to_remove = n.min(self.entries.len());
        self.entries.drain(..to_remove);
    }

    /// Get read access to the entries.
    pub fn entries(&self) -> &VecDeque<TranscriptEntry> {
        &self.entries
    }

    /// Get the number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Check if the transcript is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Replace the redaction filter.
    pub fn set_filter(&mut self, filter: Box<dyn RedactionFilter>) {
        self.filter = filter;
    }

    /// Compute non-mutating statistics about the transcript.
    pub fn summarize_stats(&self) -> TranscriptStats {
        let mut unique_commands = HashSet::new();
        let mut error_count = 0;
        let mut all_commands: Vec<String> = Vec::new();
        let mut earliest: Option<DateTime<Utc>> = None;
        let mut latest: Option<DateTime<Utc>> = None;

        for entry in &self.entries {
            match entry {
                TranscriptEntry::CommandOutput(rec) => {
                    unique_commands.insert(rec.command.clone());
                    all_commands.push(rec.command.clone());
                    if rec.exit_code != 0 {
                        error_count += 1;
                    }
                    let ts = rec.timestamp;
                    earliest = Some(earliest.map_or(ts, |e: DateTime<Utc>| e.min(ts)));
                    latest = Some(latest.map_or(ts, |l: DateTime<Utc>| l.max(ts)));
                }
                TranscriptEntry::SystemMessage(rec) => {
                    let ts = rec.timestamp;
                    earliest = Some(earliest.map_or(ts, |e: DateTime<Utc>| e.min(ts)));
                    latest = Some(latest.map_or(ts, |l: DateTime<Utc>| l.max(ts)));
                }
                TranscriptEntry::AiResponse(rec) => {
                    let ts = rec.timestamp;
                    earliest = Some(earliest.map_or(ts, |e: DateTime<Utc>| e.min(ts)));
                    latest = Some(latest.map_or(ts, |l: DateTime<Utc>| l.max(ts)));
                }
                TranscriptEntry::Summary(block) => {
                    // Include summary time range
                    earliest = Some(
                        earliest
                            .map_or(block.time_start, |e: DateTime<Utc>| e.min(block.time_start)),
                    );
                    latest = Some(
                        latest.map_or(block.time_end, |l: DateTime<Utc>| l.max(block.time_end)),
                    );
                }
            }
        }

        let last_5: Vec<String> = all_commands.iter().rev().take(5).rev().cloned().collect();

        let time_span = match (earliest, latest) {
            (Some(e), Some(l)) => Some((e, l)),
            _ => None,
        };

        TranscriptStats {
            entry_count: self.entries.len(),
            time_span,
            unique_commands,
            error_count,
            last_5_commands: last_5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::CommandRecord;
    use chrono::TimeZone;
    use std::time::Duration;

    fn make_cmd_entry(command: &str, stdout: &str) -> TranscriptEntry {
        TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: Utc::now(),
            pid: 1,
            cwd: "/home/user".to_string(),
            command: command.to_string(),
            stdout: stdout.to_string(),
            stderr: String::new(),
            exit_code: 0,
            duration: Duration::from_millis(10),
        })
    }

    fn make_large_entry(size: usize) -> TranscriptEntry {
        let data = "x".repeat(size);
        make_cmd_entry("big", &data)
    }

    #[test]
    fn append_increases_entry_count() {
        let mut t = Transcript::new(TranscriptConfig::default());
        assert_eq!(t.len(), 0);
        t.append(make_cmd_entry("ls", "file1\n"));
        assert_eq!(t.len(), 1);
        t.append(make_cmd_entry("pwd", "/home\n"));
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn estimate_tokens_approximates_len_over_4() {
        assert_eq!(Transcript::estimate_tokens("hello world"), 3); // 11 chars -> (11+3)/4 = 3
        assert_eq!(Transcript::estimate_tokens(""), 0); // (0+3)/4 = 0
        assert_eq!(Transcript::estimate_tokens("abcd"), 1); // (4+3)/4 = 1
        assert_eq!(Transcript::estimate_tokens("a"), 1); // (1+3)/4 = 1
    }

    #[test]
    fn compaction_triggers_at_token_budget() {
        let config = TranscriptConfig { token_budget: 80 };
        let mut t = Transcript::new(config);

        // Each entry: command ~2 tokens + stdout ~26 tokens + 20 overhead = ~48 tokens
        // Two entries = ~96 tokens, exceeding budget of 80
        t.append(make_cmd_entry("cmd1", &"a".repeat(100)));
        t.append(make_cmd_entry("cmd2", &"b".repeat(100)));

        // After second append, total should exceed 80 token budget, triggering compaction
        // We should see a summary block at front
        let first = t.entries().front().unwrap();
        assert!(
            matches!(first, TranscriptEntry::Summary(_)),
            "Expected summary at front after compaction, got {} entries with {} total tokens",
            t.len(),
            t.total_tokens()
        );
    }

    #[test]
    fn compaction_never_evicts_most_recent_entry() {
        // Single entry exceeding budget should be kept
        let config = TranscriptConfig { token_budget: 10 };
        let mut t = Transcript::new(config);

        t.append(make_large_entry(1000)); // Way over budget
        assert_eq!(t.len(), 1); // Still kept
        assert!(matches!(
            t.entries().front().unwrap(),
            TranscriptEntry::CommandOutput(_)
        ));
    }

    #[test]
    fn tiny_budget_never_grows_unboundedly() {
        let config = TranscriptConfig { token_budget: 50 };
        let mut t = Transcript::new(config);

        for i in 0..100 {
            t.append(make_cmd_entry(&format!("cmd{}", i), "some output"));
        }

        // Should be small -- summary + a few entries at most
        assert!(t.len() <= 5, "Expected bounded size, got {}", t.len());
    }

    #[test]
    fn noop_filter_passes_through() {
        let mut t = Transcript::new(TranscriptConfig::default());
        t.append(make_cmd_entry("secret command", "secret output"));

        if let TranscriptEntry::CommandOutput(rec) = t.entries().front().unwrap() {
            assert_eq!(rec.command, "secret command");
            assert_eq!(rec.stdout, "secret output");
        } else {
            panic!("Expected CommandOutput");
        }
    }

    #[test]
    fn custom_filter_redacts_on_append() {
        struct SecretFilter;
        impl RedactionFilter for SecretFilter {
            fn filter(&self, content: &str) -> String {
                content.replace("secret", "[REDACTED:secret]")
            }
        }

        let mut t = Transcript::new(TranscriptConfig::default());
        t.set_filter(Box::new(SecretFilter));
        t.append(make_cmd_entry("run secret-tool", "the secret output"));

        if let TranscriptEntry::CommandOutput(rec) = t.entries().front().unwrap() {
            assert_eq!(rec.command, "run [REDACTED:secret]-tool");
            assert_eq!(rec.stdout, "the [REDACTED:secret] output");
        } else {
            panic!("Expected CommandOutput");
        }
    }

    #[test]
    fn filter_applies_to_command_stdout_and_stderr() {
        struct StarFilter;
        impl RedactionFilter for StarFilter {
            fn filter(&self, content: &str) -> String {
                content.replace("password", "***")
            }
        }

        let mut t = Transcript::new(TranscriptConfig::default());
        t.set_filter(Box::new(StarFilter));

        let entry = TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: Utc::now(),
            pid: 1,
            cwd: "/".to_string(),
            command: "echo password".to_string(),
            stdout: "password\n".to_string(),
            stderr: "error: password invalid".to_string(),
            exit_code: 1,
            duration: Duration::from_millis(10),
        });
        t.append(entry);

        if let TranscriptEntry::CommandOutput(rec) = t.entries().front().unwrap() {
            assert_eq!(rec.command, "echo ***");
            assert_eq!(rec.stdout, "***\n");
            assert_eq!(rec.stderr, "error: *** invalid");
        } else {
            panic!("Expected CommandOutput");
        }
    }

    #[test]
    fn clear_removes_all_entries() {
        let mut t = Transcript::new(TranscriptConfig::default());
        t.append(make_cmd_entry("ls", "out"));
        t.append(make_cmd_entry("pwd", "out"));
        assert_eq!(t.len(), 2);

        t.clear();
        assert_eq!(t.len(), 0);
    }

    #[test]
    fn trim_removes_oldest_n_entries() {
        let mut t = Transcript::new(TranscriptConfig::default());
        t.append(make_cmd_entry("first", "out"));
        t.append(make_cmd_entry("second", "out"));
        t.append(make_cmd_entry("third", "out"));
        assert_eq!(t.len(), 3);

        t.trim(2);
        assert_eq!(t.len(), 1);

        if let TranscriptEntry::CommandOutput(rec) = t.entries().front().unwrap() {
            assert_eq!(rec.command, "third");
        } else {
            panic!("Expected CommandOutput");
        }
    }

    #[test]
    fn trim_more_than_len_clears_all() {
        let mut t = Transcript::new(TranscriptConfig::default());
        t.append(make_cmd_entry("ls", "out"));
        t.trim(100);
        assert_eq!(t.len(), 0);
    }

    #[test]
    fn summarize_stats_returns_correct_values() {
        let t1 = Utc.with_ymd_and_hms(2026, 3, 23, 10, 0, 0).unwrap();
        let t2 = Utc.with_ymd_and_hms(2026, 3, 23, 10, 30, 0).unwrap();

        let mut t = Transcript::new(TranscriptConfig::default());
        t.append(TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: t1,
            pid: 1,
            cwd: "/".to_string(),
            command: "ls".to_string(),
            stdout: "".to_string(),
            stderr: "".to_string(),
            exit_code: 0,
            duration: Duration::from_millis(10),
        }));
        t.append(TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: t2,
            pid: 2,
            cwd: "/".to_string(),
            command: "cat file".to_string(),
            stdout: "".to_string(),
            stderr: "not found".to_string(),
            exit_code: 1,
            duration: Duration::from_millis(10),
        }));
        t.append(TranscriptEntry::CommandOutput(CommandRecord {
            timestamp: t2,
            pid: 3,
            cwd: "/".to_string(),
            command: "ls".to_string(), // duplicate
            stdout: "".to_string(),
            stderr: "".to_string(),
            exit_code: 0,
            duration: Duration::from_millis(10),
        }));

        let stats = t.summarize_stats();
        assert_eq!(stats.entry_count, 3);
        assert_eq!(stats.unique_commands.len(), 2); // ls, cat file
        assert_eq!(stats.error_count, 1);
        assert_eq!(stats.last_5_commands, vec!["ls", "cat file", "ls"]);
        let (start, end) = stats.time_span.unwrap();
        assert_eq!(start, t1);
        assert_eq!(end, t2);

        // Verify non-mutating
        assert_eq!(t.len(), 3);
    }

    #[test]
    fn custom_token_budget_respected() {
        let config = TranscriptConfig { token_budget: 200 };
        let mut t = Transcript::new(config);

        // Append several entries that collectively exceed 200 tokens
        for i in 0..20 {
            t.append(make_cmd_entry(&format!("cmd{}", i), &"data ".repeat(10)));
        }

        // Should have compacted -- total tokens should be near or under 200
        assert!(
            t.total_tokens() <= 300,
            "Expected tokens near budget, got {}",
            t.total_tokens()
        );
    }

    #[test]
    fn compaction_of_entries_with_summary_blocks_merges() {
        let config = TranscriptConfig { token_budget: 100 };
        let mut t = Transcript::new(config);

        // Fill and trigger multiple compactions
        for i in 0..10 {
            t.append(make_cmd_entry(&format!("cmd{}", i), &"x".repeat(50)));
        }

        // Should have at least one summary block
        let has_summary = t
            .entries()
            .iter()
            .any(|e| matches!(e, TranscriptEntry::Summary(_)));
        assert!(has_summary, "Expected at least one summary block");
    }
}
