pub mod global;
pub mod help;
pub mod man;
pub mod manifest;
pub mod provider;
pub mod registry;

// Re-export key types
pub use global::*;
pub use help::generate_help;
pub use man::generate_man;
pub use manifest::{CommandManifest, ExecutionScope};
pub use provider::ManifestProvider;
pub use registry::ManifestRegistry;
