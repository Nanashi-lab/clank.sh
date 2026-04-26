use crate::manifest::CommandManifest;

/// Trait for types that can produce a command manifest.
///
/// Implemented by builtin command structs to provide their manifest
/// for registration in the global ManifestRegistry.
pub trait ManifestProvider {
    fn manifest() -> CommandManifest;
}
