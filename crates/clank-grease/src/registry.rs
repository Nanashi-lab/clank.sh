use crate::config::{GreaseConfig, RegistryConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSummary {
    pub name: String,
    pub version: String,
    pub registry_name: String,
    pub registry_url: String,
}

pub trait RegistryClient {
    fn search(
        &self,
        registry: &RegistryConfig,
        query: &str,
    ) -> Result<Vec<PackageSummary>, RegistryError>;

    fn resolve(
        &self,
        registry: &RegistryConfig,
        package_name: &str,
    ) -> Result<Option<PackageSummary>, RegistryError>;
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RegistryError {
    #[error("registry source not configured: {0}")]
    SourceRegistryNotConfigured(String),

    #[error("package not found: {name}")]
    PackageNotFound {
        name: String,
        source_override: Option<String>,
    },

    #[error("registry client error: {0}")]
    Client(String),
}

pub fn search<C: RegistryClient>(
    config: &GreaseConfig,
    client: &C,
    query: &str,
) -> Result<Vec<PackageSummary>, RegistryError> {
    let mut merged = Vec::new();

    for registry in &config.registries {
        let mut entries = client.search(registry, query)?;
        entries.sort_by(|a, b| {
            a.name
                .cmp(&b.name)
                .then_with(|| a.version.cmp(&b.version))
                .then_with(|| a.registry_name.cmp(&b.registry_name))
        });
        merged.extend(entries);
    }

    Ok(merged)
}

pub fn resolve_package<C: RegistryClient>(
    config: &GreaseConfig,
    client: &C,
    name: &str,
    source_override: Option<&str>,
) -> Result<PackageSummary, RegistryError> {
    if let Some(source) = source_override {
        let registry = config
            .registries
            .iter()
            .find(|registry| registry.name == source || registry.url == source)
            .ok_or_else(|| RegistryError::SourceRegistryNotConfigured(source.to_string()))?;

        if let Some(package) = client.resolve(registry, name)? {
            return Ok(package);
        }

        return Err(RegistryError::PackageNotFound {
            name: name.to_string(),
            source_override: Some(source.to_string()),
        });
    }

    for registry in &config.registries {
        if let Some(package) = client.resolve(registry, name)? {
            return Ok(package);
        }
    }

    Err(RegistryError::PackageNotFound {
        name: name.to_string(),
        source_override: None,
    })
}
