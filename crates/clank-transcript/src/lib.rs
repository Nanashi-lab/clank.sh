pub mod display;
pub mod entry;
pub mod filter;
pub mod global;
pub mod summary;
pub mod transcript;

// Re-export key types
pub use entry::{AiRecord, CommandRecord, SystemRecord, TranscriptEntry};
pub use filter::{NoOpFilter, RedactionFilter};
pub use summary::SummaryBlock;
pub use transcript::{Transcript, TranscriptConfig, TranscriptStats};

// Re-export display helper
pub use display::format_transcript;

// Re-export global singleton functions
pub use global::{init_transcript, reset_transcript_for_testing, transcript, try_transcript};
