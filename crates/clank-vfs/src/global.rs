use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

use crate::vfs::Vfs;

/// Global VFS backing store.
/// Uses RwLock<Option<...>> to support test resets (OnceLock is truly set-once).
static VFS: OnceLock<RwLock<Option<Arc<Vfs>>>> = OnceLock::new();

fn get_backing() -> &'static RwLock<Option<Arc<Vfs>>> {
    VFS.get_or_init(|| RwLock::new(None))
}

/// Initialize the global VFS. Call once at shell startup.
///
/// If the VFS is already initialized, this is a no-op (idempotent).
pub fn init_vfs(home_dir: PathBuf, tmp_dir: PathBuf) {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.is_some() {
        return; // Already initialized
    }
    let vfs = Arc::new(Vfs::new(home_dir, tmp_dir));
    *guard = Some(vfs);
}

/// Try to get a reference to the global VFS.
///
/// Returns `None` if `init_vfs()` has not been called yet.
pub fn try_vfs() -> Option<Arc<Vfs>> {
    let backing = get_backing();
    let guard = backing
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().cloned()
}

/// Get a reference to the global VFS.
///
/// # Panics
/// Panics if `init_vfs()` has not been called.
pub fn vfs() -> Arc<Vfs> {
    try_vfs().expect("vfs() called before init_vfs()")
}

/// Reset the global VFS for testing.
/// This allows tests to call init_vfs() again.
pub fn reset_vfs_for_testing() {
    let backing = get_backing();
    let mut guard = backing
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}
