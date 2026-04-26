use crate::vfs::DirEntry;

/// Return the directory entries for `/dev/`.
///
/// Four device nodes: null, stderr, stdin, stdout (alphabetical order via BTreeMap).
pub fn dev_entries() -> Vec<DirEntry> {
    vec![
        DirEntry {
            name: "null".to_string(),
            is_dir: false,
        },
        DirEntry {
            name: "stderr".to_string(),
            is_dir: false,
        },
        DirEntry {
            name: "stdin".to_string(),
            is_dir: false,
        },
        DirEntry {
            name: "stdout".to_string(),
            is_dir: false,
        },
    ]
}
