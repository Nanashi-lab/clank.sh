use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

/// Configuration for an AI provider.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderConfig {
    pub api_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

/// Top-level configuration for the ask system.
///
/// Stored in `~/.config/ask/ask.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AskConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub providers: HashMap<String, ProviderConfig>,
}

impl AskConfig {
    /// Get the default config file path.
    fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()))
                    .join(".config")
            })
            .join("ask")
            .join("ask.toml")
    }

    /// Load config from `~/.config/ask/ask.toml`.
    ///
    /// Returns default (empty) config if file does not exist or cannot be parsed.
    pub fn load() -> Self {
        Self::load_from(Self::config_path())
    }

    /// Load from a specific path (useful for testing).
    pub fn load_from(path: PathBuf) -> Self {
        if path.exists() {
            let content = fs::read_to_string(&path).unwrap_or_default();
            toml::from_str(&content).unwrap_or_default()
        } else {
            Self::default()
        }
    }

    /// Save config to `~/.config/ask/ask.toml`.
    pub fn save(&self) -> Result<(), std::io::Error> {
        self.save_to(Self::config_path())
    }

    /// Save to a specific path (useful for testing).
    pub fn save_to(&self, path: PathBuf) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content =
            toml::to_string_pretty(self).map_err(|e| std::io::Error::other(e.to_string()))?;
        fs::write(&path, content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(target_arch = "wasm32"))]
    use tempfile::TempDir;

    #[test]
    fn default_config_is_empty() {
        let config = AskConfig::default();
        assert!(config.default_model.is_none());
        assert!(config.providers.is_empty());
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn load_returns_default_when_no_file() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("nonexistent.toml");
        let config = AskConfig::load_from(path);
        assert_eq!(config, AskConfig::default());
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn save_and_load_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("ask.toml");

        let mut config = AskConfig::default();
        config.default_model = Some("sonnet".to_string());
        config.providers.insert(
            "anthropic".to_string(),
            ProviderConfig {
                api_key: "sk-test-123".to_string(),
                base_url: None,
            },
        );

        config.save_to(path.clone()).unwrap();
        let loaded = AskConfig::load_from(path);

        assert_eq!(loaded.default_model, Some("sonnet".to_string()));
        assert_eq!(loaded.providers.len(), 1);
        assert_eq!(loaded.providers["anthropic"].api_key, "sk-test-123");
        assert!(loaded.providers["anthropic"].base_url.is_none());
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn save_and_load_with_base_url() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("ask.toml");

        let mut config = AskConfig::default();
        config.providers.insert(
            "openrouter".to_string(),
            ProviderConfig {
                api_key: "or-key".to_string(),
                base_url: Some("https://openrouter.ai/api/v1".to_string()),
            },
        );

        config.save_to(path.clone()).unwrap();
        let loaded = AskConfig::load_from(path);
        assert_eq!(
            loaded.providers["openrouter"].base_url.as_deref(),
            Some("https://openrouter.ai/api/v1")
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn save_creates_parent_directories() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("deep").join("nested").join("ask.toml");

        let config = AskConfig::default();
        config.save_to(path.clone()).unwrap();
        assert!(path.exists());
    }
}
