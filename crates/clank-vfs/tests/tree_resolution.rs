use std::path::PathBuf;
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

fn make_vfs() -> Vfs {
    ensure_process_table();
    Vfs::new(PathBuf::from("/tmp/test-home"), PathBuf::from("/tmp"))
}

#[test]
fn root_has_nine_children() {
    let vfs = make_vfs();
    let entries = vfs.readdir("/").unwrap();
    assert_eq!(entries.len(), 9);
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "bin", "dev", "etc", "home", "mnt", "proc", "tmp", "usr", "var"
        ]
    );
}

#[test]
fn root_entries_are_all_dirs() {
    let vfs = make_vfs();
    let entries = vfs.readdir("/").unwrap();
    for entry in &entries {
        assert!(entry.is_dir, "{} should be a directory", entry.name);
    }
}

#[test]
fn resolve_bin_returns_dir() {
    let vfs = make_vfs();
    let resolved = vfs.resolve("/bin").unwrap();
    assert!(matches!(resolved, ResolvedNode::Dir));
}

#[test]
fn resolve_proc_returns_dir() {
    let vfs = make_vfs();
    let resolved = vfs.resolve("/proc").unwrap();
    assert!(matches!(resolved, ResolvedNode::Dir));
}

#[test]
fn resolve_nonexistent_returns_not_found() {
    let vfs = make_vfs();
    let result = vfs.resolve("/nonexistent");
    assert!(matches!(result, Err(VfsError::NotFound(_))));
}

#[test]
fn readdir_root_returns_sorted_entries() {
    let vfs = make_vfs();
    let entries = vfs.readdir("/").unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn write_to_proc_returns_readonly() {
    let vfs = make_vfs();
    let result = vfs.write("/proc/1/status", b"data");
    assert!(matches!(result, Err(VfsError::ReadOnlyFilesystem(_))));
}

#[test]
fn write_to_bin_returns_readonly() {
    let vfs = make_vfs();
    let result = vfs.write("/bin/test", b"data");
    // /bin/test doesn't exist, so NotFound. For existing read-only nodes,
    // ReadOnlyFilesystem is returned.
    assert!(matches!(
        result,
        Err(VfsError::NotFound(_)) | Err(VfsError::ReadOnlyFilesystem(_))
    ));
}

#[test]
fn stat_virtual_dir_returns_dir_permissions() {
    let vfs = make_vfs();
    let meta = vfs.stat("/bin").unwrap();
    assert!(meta.is_dir);
    assert_eq!(meta.permissions, "dr-xr-xr-x");
    assert_eq!(meta.owner, "clank clank");
}

#[test]
fn stat_virtual_file_returns_file_permissions() {
    let vfs = make_vfs();
    let meta = vfs.stat("/proc/1/status").unwrap();
    assert!(meta.is_file);
    assert_eq!(meta.permissions, "-r--r--r--");
    assert_eq!(meta.owner, "clank clank");
}

#[test]
fn is_virtual_path_for_all_roots() {
    let vfs = make_vfs();
    assert!(vfs.is_virtual_path("/"));
    assert!(vfs.is_virtual_path("/bin"));
    assert!(vfs.is_virtual_path("/dev"));
    assert!(vfs.is_virtual_path("/etc"));
    assert!(vfs.is_virtual_path("/home"));
    assert!(vfs.is_virtual_path("/mnt"));
    assert!(vfs.is_virtual_path("/proc"));
    assert!(vfs.is_virtual_path("/tmp"));
    assert!(vfs.is_virtual_path("/usr"));
    assert!(vfs.is_virtual_path("/var"));
}

#[test]
fn resolve_root_returns_dir() {
    let vfs = make_vfs();
    let resolved = vfs.resolve("/").unwrap();
    assert!(matches!(resolved, ResolvedNode::Dir));
}

#[test]
fn resolve_dev_null() {
    let vfs = make_vfs();
    let resolved = vfs.resolve("/dev/null").unwrap();
    assert!(matches!(resolved, ResolvedNode::DevNull));
}

#[test]
fn readdir_dev_shows_four_devices() {
    let vfs = make_vfs();
    let entries = vfs.readdir("/dev").unwrap();
    assert_eq!(entries.len(), 4);
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"null"));
    assert!(names.contains(&"stdin"));
    assert!(names.contains(&"stdout"));
    assert!(names.contains(&"stderr"));
}

#[test]
fn readdir_var_log_shows_log_files() {
    let vfs = make_vfs();
    let entries = vfs.readdir("/var/log").unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"shell.log"));
    assert!(names.contains(&"http.log"));
    assert!(names.contains(&"mcp.log"));
    assert!(names.contains(&"ops.log"));
}

#[test]
fn readdir_usr_shows_nested_structure() {
    let vfs = make_vfs();
    let entries = vfs.readdir("/usr").unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"bin"));
    assert!(names.contains(&"lib"));
    assert!(names.contains(&"local"));
    assert!(names.contains(&"share"));
}
