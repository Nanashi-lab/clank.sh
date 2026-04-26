use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistryConfig {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallPolicy {
    pub require_explicit_non_interactive_approval: bool,
}

impl Default for InstallPolicy {
    fn default() -> Self {
        Self {
            require_explicit_non_interactive_approval: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct GreaseConfig {
    #[serde(default)]
    pub registries: Vec<RegistryConfig>,
    #[serde(default)]
    pub install_policy: InstallPolicy,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("registry URL already configured: {0}")]
    DuplicateRegistryUrl(String),

    #[error("registry URL not configured: {0}")]
    RegistryUrlNotFound(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("failed to serialize grease config: {0}")]
    Serialize(String),
}

impl GreaseConfig {
    fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()))
                    .join(".config")
            })
            .join("clank")
            .join("grease.toml")
    }

    pub fn load() -> Self {
        Self::load_from(Self::config_path())
    }

    pub fn load_from(path: PathBuf) -> Self {
        if path.exists() {
            let content = fs::read_to_string(&path).unwrap_or_default();
            toml::from_str(&content).unwrap_or_default()
        } else {
            Self::default()
        }
    }

    pub fn save(&self) -> Result<(), ConfigError> {
        self.save_to(Self::config_path())
    }

    pub fn save_to(&self, path: PathBuf) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let content =
            toml::to_string_pretty(self).map_err(|err| ConfigError::Serialize(err.to_string()))?;
        fs::write(path, content)?;
        Ok(())
    }

    pub fn add_registry(&mut self, registry: RegistryConfig) -> Result<(), ConfigError> {
        if self
            .registries
            .iter()
            .any(|existing| existing.url == registry.url)
        {
            return Err(ConfigError::DuplicateRegistryUrl(registry.url));
        }

        self.registries.push(registry);
        Ok(())
    }

    pub fn list_registries(&self) -> &[RegistryConfig] {
        &self.registries
    }

    pub fn remove_registry_by_url(&mut self, url: &str) -> Result<RegistryConfig, ConfigError> {
        if let Some(index) = self.registries.iter().position(|entry| entry.url == url) {
            return Ok(self.registries.remove(index));
        }

        Err(ConfigError::RegistryUrlNotFound(url.to_string()))
    }
}
