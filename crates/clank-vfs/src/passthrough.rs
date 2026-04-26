use std::fs;
use std::io;
use std::path::Path;

use crate::metadata::VfsMetadata;
use crate::vfs::DirEntry;

/// Read a file from the real filesystem via passthrough.
///
/// Joins the real base path with the virtual subpath and reads the file.
pub fn passthrough_read(real_base: &Path, subpath: &str) -> io::Result<Vec<u8>> {
    let full = resolve_real_path(real_base, subpath);
    fs::read(&full)
}

/// List directory entries from the real filesystem via passthrough.
pub fn passthrough_readdir(real_base: &Path, subpath: &str) -> io::Result<Vec<DirEntry>> {
    let full = resolve_real_path(real_base, subpath);
    let mut entries = Vec::new();
    for entry in fs::read_dir(&full)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        entries.push(DirEntry {
            name: entry.file_name().to_string_lossy().to_string(),
            is_dir: file_type.is_dir(),
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

/// Get metadata from the real filesystem via passthrough.
pub fn passthrough_stat(real_base: &Path, subpath: &str) -> io::Result<VfsMetadata> {
    let full = resolve_real_path(real_base, subpath);
    let meta = fs::metadata(&full)?;
    Ok(VfsMetadata {
        is_dir: meta.is_dir(),
        is_file: meta.is_file(),
        is_symlink: meta.is_symlink(),
        size: meta.len(),
        permissions: if meta.is_dir() {
            "drwxr-xr-x".to_string()
        } else {
            "-rw-r--r--".to_string()
        },
        owner: "clank clank".to_string(),
    })
}

/// Write data to the real filesystem via passthrough.
pub fn passthrough_write(real_base: &Path, subpath: &str, data: &[u8]) -> io::Result<usize> {
    let full = resolve_real_path(real_base, subpath);
    fs::write(&full, data)?;
    Ok(data.len())
}

/// Resolve a virtual subpath against a real base path.
///
/// Strips leading slashes from subpath and joins with the base.
fn resolve_real_path(real_base: &Path, subpath: &str) -> std::path::PathBuf {
    let clean = subpath.trim_start_matches('/');
    if clean.is_empty() {
        real_base.to_path_buf()
    } else {
        real_base.join(clean)
    }
}
