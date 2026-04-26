use clank_grease::config::{GreaseConfig, RegistryConfig};
use clank_grease::registry::{
    PackageSummary, RegistryClient, RegistryError, resolve_package, search,
};
use std::collections::HashMap;

#[derive(Default)]
struct MockRegistryClient {
    search_results: HashMap<String, Vec<PackageSummary>>,
    resolve_results: HashMap<String, HashMap<String, PackageSummary>>,
}

impl MockRegistryClient {
    fn with_search_result(mut self, registry: &str, packages: Vec<PackageSummary>) -> Self {
        self.search_results.insert(registry.to_string(), packages);
        self
    }

    fn with_resolve_result(mut self, registry: &str, package: PackageSummary) -> Self {
        self.resolve_results
            .entry(registry.to_string())
            .or_default()
            .insert(package.name.clone(), package);
        self
    }
}

impl RegistryClient for MockRegistryClient {
    fn search(
        &self,
        registry: &RegistryConfig,
        _query: &str,
    ) -> Result<Vec<PackageSummary>, RegistryError> {
        Ok(self
            .search_results
            .get(&registry.name)
            .cloned()
            .unwrap_or_default())
    }

    fn resolve(
        &self,
        registry: &RegistryConfig,
        package_name: &str,
    ) -> Result<Option<PackageSummary>, RegistryError> {
        Ok(self
            .resolve_results
            .get(&registry.name)
            .and_then(|packages| packages.get(package_name).cloned()))
    }
}

fn registry(name: &str, url: &str) -> RegistryConfig {
    RegistryConfig {
        name: name.to_string(),
        url: url.to_string(),
    }
}

fn package(name: &str, version: &str, registry_name: &str, registry_url: &str) -> PackageSummary {
    PackageSummary {
        name: name.to_string(),
        version: version.to_string(),
        registry_name: registry_name.to_string(),
        registry_url: registry_url.to_string(),
    }
}

#[test]
fn search_merges_deterministically_by_registry_order_then_name() {
    let config = GreaseConfig {
        registries: vec![
            registry("alpha", "https://alpha.example"),
            registry("beta", "https://beta.example"),
        ],
        ..GreaseConfig::default()
    };

    let client = MockRegistryClient::default()
        .with_search_result(
            "alpha",
            vec![
                package("zeta", "1.0.0", "alpha", "https://alpha.example"),
                package("alpha", "1.1.0", "alpha", "https://alpha.example"),
            ],
        )
        .with_search_result(
            "beta",
            vec![
                package("alpha", "2.0.0", "beta", "https://beta.example"),
                package("beta", "2.1.0", "beta", "https://beta.example"),
            ],
        );

    let result = search(&config, &client, "a").expect("search should succeed");
    let names = result
        .iter()
        .map(|entry| format!("{}:{}", entry.registry_name, entry.name))
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec!["alpha:alpha", "alpha:zeta", "beta:alpha", "beta:beta"]
    );
}

#[test]
fn resolve_package_uses_first_configured_match_without_override() {
    let config = GreaseConfig {
        registries: vec![
            registry("primary", "https://primary.example"),
            registry("secondary", "https://secondary.example"),
        ],
        ..GreaseConfig::default()
    };

    let client = MockRegistryClient::default()
        .with_resolve_result(
            "primary",
            package("ripgrep", "13.0.0", "primary", "https://primary.example"),
        )
        .with_resolve_result(
            "secondary",
            package(
                "ripgrep",
                "14.0.0",
                "secondary",
                "https://secondary.example",
            ),
        );

    let resolved = resolve_package(&config, &client, "ripgrep", None).expect("resolved package");
    assert_eq!(resolved.registry_name, "primary");
    assert_eq!(resolved.version, "13.0.0");
}

#[test]
fn source_override_requires_configured_registry_and_ignores_order() {
    let config = GreaseConfig {
        registries: vec![
            registry("primary", "https://primary.example"),
            registry("secondary", "https://secondary.example"),
        ],
        ..GreaseConfig::default()
    };

    let client = MockRegistryClient::default().with_resolve_result(
        "secondary",
        package(
            "clank-tool",
            "1.2.3",
            "secondary",
            "https://secondary.example",
        ),
    );

    let resolved = resolve_package(&config, &client, "clank-tool", Some("secondary"))
        .expect("override should resolve secondary");
    assert_eq!(resolved.registry_name, "secondary");

    let missing_source = resolve_package(&config, &client, "clank-tool", Some("does-not-exist"));
    assert_eq!(
        missing_source,
        Err(RegistryError::SourceRegistryNotConfigured(
            "does-not-exist".to_string()
        ))
    );
}
