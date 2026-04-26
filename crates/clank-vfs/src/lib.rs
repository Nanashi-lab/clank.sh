pub mod dev_fs;
pub mod error;
pub mod global;
pub mod log_fs;
pub mod metadata;
pub mod node;
pub mod passthrough;
pub mod proc_fs;
pub mod vfs;

// Re-export key types at crate root for ergonomic imports.
pub use error::VfsError;
pub use global::{init_vfs, reset_vfs_for_testing, try_vfs, vfs};
pub use log_fs::{LogBuffer, LogEvent};
pub use metadata::VfsMetadata;
pub use node::VfsNode;
pub use vfs::{DirEntry, ResolvedNode, Vfs};
