use std::io;

/// Errors returned by VFS operations.
#[derive(Debug, thiserror::Error)]
pub enum VfsError {
    #[error("not found: {0}")]
    NotFound(String),

    #[error("not a directory: {0}")]
    NotADirectory(String),

    #[error("not a file: {0}")]
    NotAFile(String),

    #[error("read-only filesystem: {0}")]
    ReadOnlyFilesystem(String),

    #[error("I/O error: {0}")]
    IoError(#[from] io::Error),

    #[error("invalid path: {0}")]
    InvalidPath(String),
}
