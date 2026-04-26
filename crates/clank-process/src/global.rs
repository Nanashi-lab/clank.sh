use std::sync::{OnceLock, RwLock};

use crate::table::{ProcessTable, SharedProcessTable};

/// Global process table backing store.
/// Uses RwLock<Option<...>> to support test resets (OnceLock is truly set-once).
static PROCESS_TABLE: OnceLock<RwLock<Option<SharedProcessTable>>> = OnceLock::new();

fn get_backing() -> &'static RwLock<Option<SharedProcessTable>> {
    PROCESS_TABLE.get_or_init(|| RwLock::new(None))
}

/// Initialize the global process table. Call once at shell startup.
///
/// If the process table is already initialized, this is a no-op (idempotent).
pub fn init_process_table() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.is_some() {
        return; // Already initialized
    }
    let table = std::sync::Arc::new(tokio::sync::RwLock::new(ProcessTable::new()));
    *guard = Some(table);
}

/// Get a reference to the global shared process table.
///
/// # Panics
/// Panics if `init_process_table()` has not been called.
pub fn process_table() -> SharedProcessTable {
    let backing = get_backing();
    let guard = backing
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .as_ref()
        .expect("process_table() called before init_process_table()")
        .clone()
}

/// Reset the global process table for testing.
/// This allows tests to call init_process_table() again.
/// Handles poisoned locks gracefully (common in parallel test execution).
pub fn reset_process_table_for_testing() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}
