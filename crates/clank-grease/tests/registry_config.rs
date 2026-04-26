use clank_grease::config::{ConfigError, GreaseConfig, RegistryConfig};
#[cfg(not(target_arch = "wasm32"))]
use tempfile::TempDir;

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn config_roundtrip_preserves_registry_order() {
    let tmp = TempDir::new().expect("temp dir");
    let path = tmp.path().join("grease.toml");

    let mut config = GreaseConfig::default();
    config
        .add_registry(RegistryConfig {
            name: "alpha".to_string(),
            url: "https://registry-alpha.example".to_string(),
        })
        .expect("add alpha");
    config
        .add_registry(RegistryConfig {
            name: "beta".to_string(),
            url: "https://registry-beta.example".to_string(),
        })
        .expect("add beta");
    config
        .add_registry(RegistryConfig {
            name: "gamma".to_string(),
            url: "https://registry-gamma.example".to_string(),
        })
        .expect("add gamma");

    config.save_to(path.clone()).expect("save config");

    let loaded = GreaseConfig::load_from(path);
    let names = loaded
        .list_registries()
        .iter()
        .map(|entry| entry.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(names, vec!["alpha", "beta", "gamma"]);
}

#[test]
fn duplicate_registry_url_is_rejected_deterministically() {
    let mut config = GreaseConfig::default();

    config
        .add_registry(RegistryConfig {
            name: "primary".to_string(),
            url: "https://registry.example".to_string(),
        })
        .expect("first add should succeed");

    let duplicate = config.add_registry(RegistryConfig {
        name: "mirror".to_string(),
        url: "https://registry.example".to_string(),
    });

    match duplicate {
        Err(ConfigError::DuplicateRegistryUrl(url)) => {
            assert_eq!(url, "https://registry.example");
        }
        other => panic!("expected duplicate URL error, got {other:?}"),
    }
}

#[test]
fn remove_registry_preserves_remaining_order() {
    let mut config = GreaseConfig::default();
    config
        .add_registry(RegistryConfig {
            name: "first".to_string(),
            url: "https://first.example".to_string(),
        })
        .expect("add first");
    config
        .add_registry(RegistryConfig {
            name: "second".to_string(),
            url: "https://second.example".to_string(),
        })
        .expect("add second");
    config
        .add_registry(RegistryConfig {
            name: "third".to_string(),
            url: "https://third.example".to_string(),
        })
        .expect("add third");

    let removed = config
        .remove_registry_by_url("https://second.example")
        .expect("remove second");
    assert_eq!(removed.name, "second");

    let remaining = config
        .list_registries()
        .iter()
        .map(|entry| entry.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(remaining, vec!["first", "third"]);
}
