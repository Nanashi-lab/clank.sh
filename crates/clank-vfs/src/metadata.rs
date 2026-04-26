/// Synthetic metadata for VFS entries, analogous to `stat` output.
#[derive(Debug, Clone)]
pub struct VfsMetadata {
    pub is_dir: bool,
    pub is_file: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub permissions: String,
    pub owner: String,
}

impl VfsMetadata {
    /// Metadata for a synthetic directory (dr-xr-xr-x).
    pub fn synthetic_dir() -> Self {
        Self {
            is_dir: true,
            is_file: false,
            is_symlink: false,
            size: 0,
            permissions: "dr-xr-xr-x".to_string(),
            owner: "clank clank".to_string(),
        }
    }

    /// Metadata for a synthetic file (-r--r--r--) with a given size.
    pub fn synthetic_file(size: u64) -> Self {
        Self {
            is_dir: false,
            is_file: true,
            is_symlink: false,
            size,
            permissions: "-r--r--r--".to_string(),
            owner: "clank clank".to_string(),
        }
    }

    /// Metadata for a synthetic symlink (lr-xr-xr-x).
    pub fn synthetic_symlink() -> Self {
        Self {
            is_dir: false,
            is_file: false,
            is_symlink: true,
            size: 0,
            permissions: "lr-xr-xr-x".to_string(),
            owner: "clank clank".to_string(),
        }
    }
}
