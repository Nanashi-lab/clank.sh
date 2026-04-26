//! Passthrough tests require real filesystem access (tempfile crate).
//! These are skipped on wasm32 targets where tempfile::tempdir() panics.
#![cfg(not(target_arch = "wasm32"))]

use std::sync::Once;

use clank_process::{init_process_table, reset_process_table_for_testing};
use clank_vfs::Vfs;

static INIT: Once = Once::new();

fn ensure_process_table() {
    INIT.call_once(|| {
        reset_process_table_for_testing();
        init_process_table();
    });
}

fn setup_with_tmpdir(tmp: &tempfile::TempDir) -> Vfs {
    ensure_process_table();
    Vfs::new(tmp.path().to_path_buf(), tmp.path().to_path_buf())
}

#[test]
fn passthrough_stat_on_real_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let vfs = setup_with_tmpdir(&tmp);

    let meta = vfs.stat("/tmp").unwrap();
    assert!(meta.is_dir);
}

#[test]
fn passthrough_readdir_on_real_dir() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("hello.txt"), "world").unwrap();

    let vfs = setup_with_tmpdir(&tmp);

    let entries = vfs.readdir("/tmp").unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"hello.txt"));
}

#[test]
fn passthrough_read_real_file() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("data.txt"), "file content").unwrap();

    let vfs = setup_with_tmpdir(&tmp);

    let content = vfs.read("/tmp/data.txt").unwrap();
    assert_eq!(String::from_utf8(content).unwrap(), "file content");
}

#[test]
fn passthrough_write_real_file() {
    let tmp = tempfile::tempdir().unwrap();
    let vfs = setup_with_tmpdir(&tmp);

    let data = b"written data";
    let count = vfs.write("/tmp/output.txt", data).unwrap();
    assert_eq!(count, data.len());

    let actual = std::fs::read_to_string(tmp.path().join("output.txt")).unwrap();
    assert_eq!(actual, "written data");
}

#[test]
fn passthrough_stat_on_real_file() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("test.txt"), "hello").unwrap();

    let vfs = setup_with_tmpdir(&tmp);

    let meta = vfs.stat("/tmp/test.txt").unwrap();
    assert!(meta.is_file);
    assert!(!meta.is_dir);
    assert_eq!(meta.size, 5);
}

#[test]
fn passthrough_nonexistent_file_returns_error() {
    let tmp = tempfile::tempdir().unwrap();
    let vfs = setup_with_tmpdir(&tmp);

    let result = vfs.read("/tmp/nonexistent.txt");
    assert!(result.is_err());
}

#[test]
fn home_passthrough_stat() {
    let tmp = tempfile::tempdir().unwrap();
    let vfs = setup_with_tmpdir(&tmp);

    let meta = vfs.stat("/home").unwrap();
    assert!(meta.is_dir);
}

#[test]
fn home_passthrough_resolves_subdir() {
    // Simulates the /home/<user> pattern: /home/ maps to a real parent dir
    // containing a subdirectory, and /home/<subdir> should resolve through.
    let tmp = tempfile::tempdir().unwrap();
    let user_dir = tmp.path().join("alice");
    std::fs::create_dir(&user_dir).unwrap();
    std::fs::write(user_dir.join("profile.txt"), "hello alice").unwrap();

    // home_dir = tmp (parent), so /home/alice -> tmp/alice (real)
    ensure_process_table();
    let vfs = Vfs::new(tmp.path().to_path_buf(), tmp.path().to_path_buf());

    // stat /home/alice should succeed
    let meta = vfs.stat("/home/alice").unwrap();
    assert!(meta.is_dir);

    // readdir /home/alice should list profile.txt
    let entries = vfs.readdir("/home/alice").unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"profile.txt"));

    // read /home/alice/profile.txt should work
    let content = vfs.read("/home/alice/profile.txt").unwrap();
    assert_eq!(String::from_utf8(content).unwrap(), "hello alice");
}

#[test]
fn home_passthrough_lists_subdirs() {
    // /home/ should list child directories, not contents of a single home dir.
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("alice")).unwrap();
    std::fs::create_dir(tmp.path().join("bob")).unwrap();

    ensure_process_table();
    let vfs = Vfs::new(tmp.path().to_path_buf(), tmp.path().to_path_buf());

    let entries = vfs.readdir("/home").unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"alice"));
    assert!(names.contains(&"bob"));
}
