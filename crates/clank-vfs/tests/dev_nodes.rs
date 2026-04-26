use std::sync::Once;

use clank_process::{init_process_table, reset_process_table_for_testing};
use clank_vfs::{ResolvedNode, Vfs, VfsError};

static INIT: Once = Once::new();

fn ensure_process_table() {
    INIT.call_once(|| {
        reset_process_table_for_testing();
        init_process_table();
    });
}

fn setup() -> Vfs {
    ensure_process_table();
    Vfs::new(
        std::path::PathBuf::from("/tmp/test-home"),
        std::path::PathBuf::from("/tmp"),
    )
}

#[test]
fn dev_null_read_returns_empty() {
    let vfs = setup();
    let content = vfs.read("/dev/null").unwrap();
    assert!(content.is_empty(), "/dev/null should return empty on read");
}

#[test]
fn dev_null_write_returns_ok_count() {
    let vfs = setup();
    let data = b"this should be discarded";
    let result = vfs.write("/dev/null", data).unwrap();
    assert_eq!(result, data.len(), "/dev/null should accept writes");
}

#[test]
fn dev_null_resolves_correctly() {
    let vfs = setup();
    let resolved = vfs.resolve("/dev/null").unwrap();
    assert!(matches!(resolved, ResolvedNode::DevNull));
}

#[test]
fn dev_stdin_resolves() {
    let vfs = setup();
    let resolved = vfs.resolve("/dev/stdin").unwrap();
    assert!(matches!(resolved, ResolvedNode::DevStdin));
}

#[test]
fn dev_stdout_resolves() {
    let vfs = setup();
    let resolved = vfs.resolve("/dev/stdout").unwrap();
    assert!(matches!(resolved, ResolvedNode::DevStdout));
}

#[test]
fn dev_stderr_resolves() {
    let vfs = setup();
    let resolved = vfs.resolve("/dev/stderr").unwrap();
    assert!(matches!(resolved, ResolvedNode::DevStderr));
}

#[test]
fn stat_dev_null_shows_file() {
    let vfs = setup();
    let meta = vfs.stat("/dev/null").unwrap();
    assert!(meta.is_file);
    assert!(!meta.is_dir);
    assert_eq!(meta.permissions, "-r--r--r--");
}

#[test]
fn write_to_dev_stdin_returns_readonly() {
    let vfs = setup();
    let result = vfs.write("/dev/stdin", b"data");
    assert!(matches!(result, Err(VfsError::ReadOnlyFilesystem(_))));
}
