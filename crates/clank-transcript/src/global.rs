use std::sync::{Arc, OnceLock, RwLock};

use crate::transcript::{Transcript, TranscriptConfig};

/// Global transcript backing store.
/// Uses RwLock<Option<...>> to support test resets (OnceLock is truly set-once).
static TRANSCRIPT: OnceLock<RwLock<Option<Arc<RwLock<Transcript>>>>> = OnceLock::new();

fn get_backing() -> &'static RwLock<Option<Arc<RwLock<Transcript>>>> {
    TRANSCRIPT.get_or_init(|| RwLock::new(None))
}

/// Initialize the global transcript. Call once at shell startup.
///
/// If the transcript is already initialized, this is a no-op (idempotent).
pub fn init_transcript(config: TranscriptConfig) {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.is_some() {
        return; // Already initialized
    }
    let transcript = Arc::new(RwLock::new(Transcript::new(config)));
    *guard = Some(transcript);
}

/// Try to get a reference to the global transcript.
///
/// Returns `None` if `init_transcript()` has not been called yet.
pub fn try_transcript() -> Option<Arc<RwLock<Transcript>>> {
    let backing = get_backing();
    let guard = backing
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().cloned()
}

/// Get a reference to the global transcript.
///
/// # Panics
/// Panics if `init_transcript()` has not been called.
pub fn transcript() -> Arc<RwLock<Transcript>> {
    try_transcript().expect("transcript() called before init_transcript()")
}

/// Reset the global transcript for testing.
/// This allows tests to call `init_transcript()` again.
pub fn reset_transcript_for_testing() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests run sequentially with reset to avoid interference.
    // Each test resets before and after.

    #[test]
    fn try_transcript_returns_none_before_init() {
        reset_transcript_for_testing();
        assert!(try_transcript().is_none());
    }

    #[test]
    fn init_then_transcript_returns_valid_arc() {
        reset_transcript_for_testing();
        init_transcript(TranscriptConfig::default());
        let t = transcript();
        let guard = t.read().unwrap();
        assert_eq!(guard.len(), 0);
        reset_transcript_for_testing();
    }

    #[test]
    fn try_transcript_returns_some_after_init() {
        reset_transcript_for_testing();
        init_transcript(TranscriptConfig::default());
        assert!(try_transcript().is_some());
        reset_transcript_for_testing();
    }

    #[test]
    fn init_is_idempotent() {
        reset_transcript_for_testing();
        init_transcript(TranscriptConfig { token_budget: 500 });
        init_transcript(TranscriptConfig {
            token_budget: 99999,
        }); // should be no-op

        // Verify the first config was kept (budget 500, not 99999)
        let t = transcript();
        let mut guard = t.write().unwrap();
        // Append a large entry -- if budget were 99999 it wouldn't compact
        for _ in 0..20 {
            guard.append(crate::TranscriptEntry::SystemMessage(
                crate::entry::SystemRecord {
                    timestamp: chrono::Utc::now(),
                    message: "x".repeat(200),
                },
            ));
        }
        // With budget 500, compaction should have kicked in
        assert!(guard.len() < 20);
        reset_transcript_for_testing();
    }

    #[test]
    fn reset_allows_reinit() {
        reset_transcript_for_testing();
        init_transcript(TranscriptConfig::default());
        assert!(try_transcript().is_some());

        reset_transcript_for_testing();
        assert!(try_transcript().is_none());

        init_transcript(TranscriptConfig::default());
        assert!(try_transcript().is_some());
        reset_transcript_for_testing();
    }

    #[test]
    fn concurrent_reads_work() {
        reset_transcript_for_testing();
        init_transcript(TranscriptConfig::default());
        let t = transcript();

        // On wasm32, threads are not available; verify concurrent read-locks
        // are possible from the same thread instead.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let handles: Vec<_> = (0..4)
                .map(|_| {
                    let t = t.clone();
                    std::thread::spawn(move || {
                        let guard = t.read().unwrap();
                        guard.len()
                    })
                })
                .collect();

            for handle in handles {
                let len = handle.join().unwrap();
                assert_eq!(len, 0);
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            // Multiple read locks from the same thread should not deadlock
            let g1 = t.read().unwrap();
            let g2 = t.read().unwrap();
            assert_eq!(g1.len(), 0);
            assert_eq!(g2.len(), 0);
        }

        reset_transcript_for_testing();
    }
}
