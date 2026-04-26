use std::sync::{Arc, OnceLock, RwLock};

use crate::registry::ManifestRegistry;

/// Global manifest registry backing store.
/// Uses `RwLock<Option<...>>` to support test resets (OnceLock is truly set-once).
static MANIFEST_REGISTRY: OnceLock<RwLock<Option<Arc<RwLock<ManifestRegistry>>>>> = OnceLock::new();

fn get_backing() -> &'static RwLock<Option<Arc<RwLock<ManifestRegistry>>>> {
    MANIFEST_REGISTRY.get_or_init(|| RwLock::new(None))
}

/// Initialize the global manifest registry. Call once at shell startup.
///
/// If already initialized, this is a no-op (idempotent).
pub fn init_manifest_registry() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.is_some() {
        return;
    }
    let registry = Arc::new(RwLock::new(ManifestRegistry::new()));
    *guard = Some(registry);
}

/// Try to get a reference to the global manifest registry.
///
/// Returns `None` if `init_manifest_registry()` has not been called yet.
pub fn try_registry() -> Option<Arc<RwLock<ManifestRegistry>>> {
    let backing = get_backing();
    let guard = backing
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().cloned()
}

/// Get a reference to the global manifest registry.
///
/// # Panics
/// Panics if `init_manifest_registry()` has not been called.
pub fn manifest_registry() -> Arc<RwLock<ManifestRegistry>> {
    try_registry().expect("manifest_registry() called before init_manifest_registry()")
}

/// Mutex to serialize tests that touch the global manifest registry.
#[cfg(test)]
pub static TEST_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Reset the global manifest registry for testing.
/// This allows tests to call `init_manifest_registry()` again.
pub fn reset_registry_for_testing() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn try_registry_returns_none_before_init() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_registry_for_testing();
        assert!(try_registry().is_none());
    }

    #[test]
    fn init_then_try_registry_roundtrip() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_registry_for_testing();
        init_manifest_registry();
        assert!(try_registry().is_some());
        reset_registry_for_testing();
    }

    #[test]
    fn reset_clears_singleton() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_registry_for_testing();
        init_manifest_registry();
        assert!(try_registry().is_some());

        reset_registry_for_testing();
        assert!(try_registry().is_none());

        // Can re-init after reset
        init_manifest_registry();
        assert!(try_registry().is_some());
        reset_registry_for_testing();
    }

    #[test]
    fn manifest_registry_returns_usable_registry() {
        let _lock = TEST_MUTEX.lock().unwrap();
        reset_registry_for_testing();
        init_manifest_registry();

        let reg = manifest_registry();
        let guard = reg.read().unwrap();
        // Fresh registry has no commands
        assert_eq!(guard.names().count(), 0);
        drop(guard);
        reset_registry_for_testing();
    }
}
