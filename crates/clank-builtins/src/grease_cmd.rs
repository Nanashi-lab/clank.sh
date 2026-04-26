use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_grease::config::{ConfigError, GreaseConfig, RegistryConfig};
use clank_grease::registry::{self, PackageSummary, RegistryClient, RegistryError};
use clank_grease::trust::{
    CapabilityApprovalResult, PackageArtifact, SignatureMaterial, SignatureVerifier,
    TransparencyProof, TransparencyVerifier, TrustError, validate_capability_approval,
    validate_trust,
};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clank_prompts::{derive_prompt_artifact, parse_prompt_markdown};
use clap::{Args, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::clank_cmd::ClankError;

#[derive(Parser, Debug)]
#[command(name = "grease", disable_help_flag = true)]
pub struct GreaseCommand {
    #[command(subcommand)]
    pub subcommand: GreaseSubcommand,
}

#[derive(Subcommand, Debug)]
pub enum GreaseSubcommand {
    /// Install a package from configured registries
    Install(InstallArgs),
    /// Remove an installed package and derived artifacts
    Remove(RemoveArgs),
    /// List installed packages
    List(ListArgs),
    /// Search package registries
    Search(SearchArgs),
    /// Manage configured registries
    Registry(RegistryArgs),
}

#[derive(Args, Debug)]
pub struct InstallArgs {
    pub package: String,
    /// Registry name or URL override
    #[arg(long)]
    pub source: Option<String>,
    /// Explicitly approve capability installation for non-interactive contexts
    #[arg(long)]
    pub yes: bool,
}

#[derive(Args, Debug)]
pub struct RemoveArgs {
    pub package: String,
}

#[derive(Args, Debug)]
pub struct ListArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct SearchArgs {
    pub query: String,
    /// Registry name or URL override
    #[arg(long)]
    pub source: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct RegistryArgs {
    #[command(subcommand)]
    pub subcommand: RegistrySubcommand,
}

#[derive(Subcommand, Debug)]
pub enum RegistrySubcommand {
    Add(RegistryAddArgs),
    List(RegistryListArgs),
    Remove(RegistryRemoveArgs),
}

#[derive(Args, Debug)]
pub struct RegistryAddArgs {
    pub url: String,
    #[arg(long)]
    pub name: String,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct RegistryListArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct RegistryRemoveArgs {
    /// Registry URL or name
    pub registry: String,
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstalledPackageRecord {
    pub package: String,
    pub package_id: String,
    pub version: String,
    pub source: String,
    pub commands: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum InventoryError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("failed to parse installed package inventory: {0}")]
    Parse(String),
    #[error("failed to serialize installed package inventory: {0}")]
    Serialize(String),
}

#[derive(Debug, thiserror::Error)]
pub enum GreaseInstallError {
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error(transparent)]
    Trust(#[from] TrustError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Inventory(#[from] InventoryError),
    #[error("package `{0}` is already installed")]
    AlreadyInstalled(String),
    #[error(
        "package `{package}` rejected: manifest required for executable `{executable}` ({reason})"
    )]
    ManifestRejected {
        package: String,
        executable: String,
        reason: String,
    },
    #[error("registry package metadata missing for `{0}`")]
    MissingMetadata(String),
    #[error("invalid signature hex in registry metadata")]
    InvalidSignatureHex,
    #[error("capability approval denied for `{0}`")]
    CapabilityDenied(String),
    #[error("package `{0}` is not installed")]
    NotInstalled(String),
}

impl ManifestProvider for GreaseCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("grease", "Manage prompt/script packages");
        m.execution_scope = ExecutionScope::Subprocess;
        m.help_text =
            "Install, remove, list, and search packages; manage package registries.".to_string();
        m = m
            .with_subcommand(CommandManifest::builder(
                "install",
                "Install a package from configured registries",
            ))
            .with_subcommand(CommandManifest::builder(
                "remove",
                "Remove an installed package and derived artifacts",
            ))
            .with_subcommand(CommandManifest::builder("list", "List installed packages"))
            .with_subcommand(CommandManifest::builder(
                "search",
                "Search package registries",
            ))
            .with_subcommand(
                CommandManifest::builder("registry", "Manage configured registries")
                    .with_subcommand(CommandManifest::builder("add", "Add a registry"))
                    .with_subcommand(CommandManifest::builder("list", "List registries"))
                    .with_subcommand(CommandManifest::builder("remove", "Remove a registry")),
            );
        m
    }
}

impl builtins::Command for GreaseCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        match &self.subcommand {
            GreaseSubcommand::Install(args) => handle_install(context, args),
            GreaseSubcommand::Remove(args) => handle_remove(context, args),
            GreaseSubcommand::List(args) => handle_list(context, args),
            GreaseSubcommand::Search(args) => handle_search(context, args),
            GreaseSubcommand::Registry(args) => handle_registry(context, args),
        }
    }
}

fn handle_install(
    context: ExecutionContext<'_>,
    args: &InstallArgs,
) -> Result<ExecutionResult, ClankError> {
    let mut config = GreaseConfig::load();
    if config.registries.is_empty() {
        writeln!(
            context.stderr(),
            "no registries configured; add one with `grease registry add`"
        )?;
        return Ok(ExecutionResult::new(1));
    }

    let source = args.source.as_deref();
    let data_dir = grease_data_dir();
    let bin_dir = grease_bin_dir();
    let requested_capabilities =
        requested_capabilities_for_package(&config, &args.package, source).unwrap_or_default();
    let disclosure = render_capability_disclosure(&requested_capabilities);
    if !disclosure.is_empty() {
        write!(context.stderr(), "{disclosure}")?;
    }

    let interactive = install_is_interactive();
    let explicit_approval = if args.yes {
        true
    } else if interactive {
        prompt_capability_approval(context.stderr())?
    } else {
        false
    };

    match install_package(
        &mut config,
        &args.package,
        source,
        explicit_approval,
        interactive,
        &data_dir,
        &bin_dir,
    ) {
        Ok(record) => {
            writeln!(
                context.stdout(),
                "Installed {} {} ({})",
                record.package,
                record.version,
                record.package_id
            )?;
            Ok(ExecutionResult::success())
        }
        Err(err) => {
            writeln!(context.stderr(), "{err}")?;
            Ok(ExecutionResult::new(1))
        }
    }
}

fn handle_remove(
    context: ExecutionContext<'_>,
    args: &RemoveArgs,
) -> Result<ExecutionResult, ClankError> {
    let data_dir = grease_data_dir();
    let bin_dir = grease_bin_dir();
    match remove_package(&args.package, &data_dir, &bin_dir) {
        Ok(()) => {
            writeln!(context.stdout(), "Removed package {}", args.package)?;
            Ok(ExecutionResult::success())
        }
        Err(err) => {
            writeln!(context.stderr(), "{err}")?;
            Ok(ExecutionResult::new(1))
        }
    }
}

fn handle_list(
    context: ExecutionContext<'_>,
    args: &ListArgs,
) -> Result<ExecutionResult, ClankError> {
    let inventory = match load_inventory() {
        Ok(items) => items,
        Err(err) => {
            writeln!(context.stderr(), "failed to read installed packages: {err}")?;
            return Ok(ExecutionResult::new(1));
        }
    };

    let output = format_installed_output(&inventory, args.json)
        .map_err(|err| ClankError::Io(std::io::Error::other(err)))?;
    write!(context.stdout(), "{output}")?;
    Ok(ExecutionResult::success())
}

fn handle_search(
    context: ExecutionContext<'_>,
    args: &SearchArgs,
) -> Result<ExecutionResult, ClankError> {
    let config = GreaseConfig::load();
    let client = FsRegistryClient;

    let results = if let Some(source) = args.source.as_deref() {
        match registry::resolve_package(&config, &client, &args.query, Some(source)) {
            Ok(pkg) => vec![pkg],
            Err(err) => return registry_error_result(context, err),
        }
    } else {
        match registry::search(&config, &client, &args.query) {
            Ok(results) => results,
            Err(err) => return registry_error_result(context, err),
        }
    };

    let output = format_search_output(&results, args.json)
        .map_err(|err| ClankError::Io(std::io::Error::other(err)))?;
    write!(context.stdout(), "{output}")?;
    Ok(ExecutionResult::success())
}

fn handle_registry(
    context: ExecutionContext<'_>,
    args: &RegistryArgs,
) -> Result<ExecutionResult, ClankError> {
    match &args.subcommand {
        RegistrySubcommand::Add(add) => {
            let mut config = GreaseConfig::load();
            if let Err(err) = config.add_registry(RegistryConfig {
                name: add.name.clone(),
                url: add.url.clone(),
            }) {
                return config_error_result(context, err);
            }
            if let Err(err) = config.save() {
                return config_error_result(context, err);
            }

            if add.json {
                write_json(
                    context.stdout(),
                    &serde_json::json!({
                        "ok": true,
                        "name": add.name,
                        "url": add.url,
                    }),
                )?;
            } else {
                writeln!(
                    context.stdout(),
                    "Added registry {} ({})",
                    add.name,
                    add.url
                )?;
            }
            Ok(ExecutionResult::success())
        }
        RegistrySubcommand::List(list) => {
            let config = GreaseConfig::load();
            let output = format_registry_output(config.list_registries(), list.json)
                .map_err(|err| ClankError::Io(std::io::Error::other(err)))?;
            write!(context.stdout(), "{output}")?;
            Ok(ExecutionResult::success())
        }
        RegistrySubcommand::Remove(remove) => {
            let mut config = GreaseConfig::load();
            let removed = if let Ok(removed) = config.remove_registry_by_url(&remove.registry) {
                removed
            } else if let Some(entry) = config
                .registries
                .iter()
                .find(|entry| entry.name == remove.registry)
                .cloned()
            {
                match config.remove_registry_by_url(&entry.url) {
                    Ok(value) => value,
                    Err(err) => return config_error_result(context, err),
                }
            } else {
                return config_error_result(
                    context,
                    ConfigError::RegistryUrlNotFound(remove.registry.clone()),
                );
            };

            if let Err(err) = config.save() {
                return config_error_result(context, err);
            }

            if remove.json {
                write_json(
                    context.stdout(),
                    &serde_json::json!({
                        "ok": true,
                        "name": removed.name,
                        "url": removed.url,
                    }),
                )?;
            } else {
                writeln!(
                    context.stdout(),
                    "Removed registry {} ({})",
                    removed.name,
                    removed.url
                )?;
            }
            Ok(ExecutionResult::success())
        }
    }
}

fn config_error_result(
    context: ExecutionContext<'_>,
    err: ConfigError,
) -> Result<ExecutionResult, ClankError> {
    writeln!(context.stderr(), "{err}")?;
    Ok(ExecutionResult::new(1))
}

fn registry_error_result(
    context: ExecutionContext<'_>,
    err: RegistryError,
) -> Result<ExecutionResult, ClankError> {
    writeln!(context.stderr(), "{err}")?;
    Ok(ExecutionResult::new(1))
}

fn write_json<W: Write, T: Serialize>(mut out: W, value: &T) -> Result<(), ClankError> {
    serde_json::to_writer_pretty(&mut out, value)
        .map_err(|err| ClankError::Io(std::io::Error::other(err)))?;
    writeln!(out)?;
    Ok(())
}

fn format_registry_output(registries: &[RegistryConfig], json: bool) -> Result<String, String> {
    if json {
        return serde_json::to_string_pretty(registries)
            .map(|mut s| {
                s.push('\n');
                s
            })
            .map_err(|err| err.to_string());
    }

    if registries.is_empty() {
        return Ok("No registries configured.\n".to_string());
    }

    let mut out = String::from("NAME             URL\n");
    for entry in registries {
        out.push_str(&format!("{:<16} {}\n", entry.name, entry.url));
    }
    Ok(out)
}

pub fn render_registry_output(registries: &[RegistryConfig], json: bool) -> Result<String, String> {
    format_registry_output(registries, json)
}

fn format_search_output(results: &[PackageSummary], json: bool) -> Result<String, String> {
    if json {
        let json_rows: Vec<_> = results
            .iter()
            .map(|row| {
                serde_json::json!({
                    "name": row.name,
                    "version": row.version,
                    "registry_name": row.registry_name,
                    "registry_url": row.registry_url,
                })
            })
            .collect();
        return serde_json::to_string_pretty(&json_rows)
            .map(|mut s| {
                s.push('\n');
                s
            })
            .map_err(|err| err.to_string());
    }

    if results.is_empty() {
        return Ok("No packages found.\n".to_string());
    }

    let mut out = String::from("PACKAGE          VERSION    REGISTRY\n");
    for row in results {
        out.push_str(&format!(
            "{:<16} {:<10} {}\n",
            row.name, row.version, row.registry_name
        ));
    }
    Ok(out)
}

pub fn render_search_output(results: &[PackageSummary], json: bool) -> Result<String, String> {
    format_search_output(results, json)
}

fn format_installed_output(
    installed: &[InstalledPackageRecord],
    json: bool,
) -> Result<String, String> {
    if json {
        return serde_json::to_string_pretty(installed)
            .map(|mut s| {
                s.push('\n');
                s
            })
            .map_err(|err| err.to_string());
    }

    if installed.is_empty() {
        return Ok("No packages installed.\n".to_string());
    }

    let mut out = String::from("PACKAGE          VERSION    COMMANDS\n");
    for package in installed {
        let commands = if package.commands.is_empty() {
            "-".to_string()
        } else {
            package.commands.join(",")
        };
        out.push_str(&format!(
            "{:<16} {:<10} {}\n",
            package.package, package.version, commands
        ));
    }
    Ok(out)
}

pub fn render_installed_output(
    installed: &[InstalledPackageRecord],
    json: bool,
) -> Result<String, String> {
    format_installed_output(installed, json)
}

fn grease_data_dir() -> PathBuf {
    if let Ok(override_path) = std::env::var("CLANK_GREASE_DATA_DIR") {
        return PathBuf::from(override_path);
    }

    dirs::data_dir()
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()))
                .join(".local")
                .join("share")
        })
        .join("clank")
        .join("grease")
}

fn grease_bin_dir() -> PathBuf {
    if let Ok(override_path) = std::env::var("CLANK_GREASE_BIN_DIR") {
        return PathBuf::from(override_path);
    }
    PathBuf::from("/usr/lib/prompts/bin")
}

fn manifests_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("manifests")
}

fn inventory_path_for_data_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("installed.json")
}

fn load_inventory() -> Result<Vec<InstalledPackageRecord>, InventoryError> {
    load_inventory_from(&grease_data_dir())
}

fn load_inventory_from(data_dir: &Path) -> Result<Vec<InstalledPackageRecord>, InventoryError> {
    let path = inventory_path_for_data_dir(data_dir);
    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = fs::read_to_string(path)?;
    serde_json::from_str(&content).map_err(|err| InventoryError::Parse(err.to_string()))
}

fn save_inventory_to(
    data_dir: &Path,
    items: &[InstalledPackageRecord],
) -> Result<(), InventoryError> {
    let path = inventory_path_for_data_dir(data_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_string_pretty(items)
        .map_err(|err| InventoryError::Serialize(err.to_string()))?;
    fs::write(path, format!("{payload}\n"))?;
    Ok(())
}

struct FsRegistryClient;

impl RegistryClient for FsRegistryClient {
    fn search(
        &self,
        registry: &RegistryConfig,
        query: &str,
    ) -> Result<Vec<PackageSummary>, RegistryError> {
        let index = read_registry_index(registry)?;
        Ok(index
            .into_iter()
            .filter(|entry| entry.name.contains(query))
            .map(|entry| PackageSummary {
                name: entry.name,
                version: entry.version,
                registry_name: registry.name.clone(),
                registry_url: registry.url.clone(),
            })
            .collect())
    }

    fn resolve(
        &self,
        registry: &RegistryConfig,
        package_name: &str,
    ) -> Result<Option<PackageSummary>, RegistryError> {
        let index = read_registry_index(registry)?;
        Ok(index
            .into_iter()
            .find(|entry| entry.name == package_name)
            .map(|entry| PackageSummary {
                name: entry.name,
                version: entry.version,
                registry_name: registry.name.clone(),
                registry_url: registry.url.clone(),
            }))
    }
}

#[derive(serde::Deserialize, Clone)]
struct FsRegistryEntry {
    name: String,
    version: String,
    package_id: Option<String>,
    package_dir: Option<PathBuf>,
    digest_hex: Option<String>,
    signature_hex: Option<String>,
    signature_metadata: Option<String>,
    transparency_log_id: Option<String>,
    transparency_entry: Option<String>,
    #[serde(default)]
    capabilities: Vec<String>,
}

#[derive(serde::Deserialize)]
struct FsRegistryIndex {
    packages: Vec<FsRegistryEntry>,
}

fn read_registry_index(registry: &RegistryConfig) -> Result<Vec<FsRegistryEntry>, RegistryError> {
    let path = file_registry_index_path(&registry.url).ok_or_else(|| {
        RegistryError::Client(format!("unsupported registry URL: {}", registry.url))
    })?;

    if !path.exists() {
        return Ok(Vec::new());
    }

    let data = fs::read_to_string(path).map_err(|err| RegistryError::Client(err.to_string()))?;
    let parsed: FsRegistryIndex =
        serde_json::from_str(&data).map_err(|err| RegistryError::Client(err.to_string()))?;
    Ok(parsed.packages)
}

fn find_registry_entry(
    registry: &RegistryConfig,
    package_name: &str,
) -> Result<FsRegistryEntry, GreaseInstallError> {
    let index = read_registry_index(registry)?;
    index
        .into_iter()
        .find(|entry| entry.name == package_name)
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package_name.to_string()))
}

fn requested_capabilities_for_package(
    config: &GreaseConfig,
    package: &str,
    source_override: Option<&str>,
) -> Result<Vec<String>, GreaseInstallError> {
    let client = FsRegistryClient;
    let resolved = registry::resolve_package(config, &client, package, source_override)?;
    let registry_cfg = config
        .registries
        .iter()
        .find(|entry| entry.name == resolved.registry_name && entry.url == resolved.registry_url)
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package.to_string()))?;
    let entry = find_registry_entry(registry_cfg, package)?;
    Ok(entry.capabilities)
}

fn render_capability_disclosure(capabilities: &[String]) -> String {
    if capabilities.is_empty() {
        return String::new();
    }

    let mut out = String::from("Requested capabilities:\n");
    for capability in capabilities {
        out.push_str("  - ");
        out.push_str(capability);
        out.push('\n');
    }
    out
}

fn install_is_interactive() -> bool {
    if let Ok(value) = std::env::var("CLANK_GREASE_TEST_INTERACTIVE") {
        return matches!(value.as_str(), "1" | "true" | "yes" | "on");
    }

    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

fn prompt_capability_approval(mut stderr: impl Write) -> Result<bool, ClankError> {
    if let Ok(value) = std::env::var("CLANK_GREASE_TEST_APPROVAL") {
        return Ok(matches!(value.as_str(), "1" | "true" | "yes" | "y" | "Y"));
    }

    write!(stderr, "Approve capability request? [y/N]: ")?;
    stderr.flush()?;

    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    let decision = matches!(input.trim(), "y" | "Y" | "yes" | "YES" | "Yes");
    Ok(decision)
}

fn file_registry_index_path(url: &str) -> Option<PathBuf> {
    let prefix = "file://";
    let path = url.strip_prefix(prefix)?;
    Some(Path::new(path).join("index.json"))
}

struct DigestSignatureVerifier;

impl SignatureVerifier for DigestSignatureVerifier {
    fn verify(&self, metadata: &[u8], signature: &[u8]) -> bool {
        let expected = Sha256::digest(metadata);
        expected.as_slice() == signature
    }
}

struct StrictTransparencyVerifier;

impl TransparencyVerifier for StrictTransparencyVerifier {
    fn verify(&self, proof: &TransparencyProof<'_>) -> bool {
        proof.entry == format!("{}:ok", proof.log_id).as_bytes()
    }
}

fn install_package(
    config: &mut GreaseConfig,
    package: &str,
    source_override: Option<&str>,
    explicit_approval: bool,
    interactive: bool,
    data_dir: &Path,
    bin_dir: &Path,
) -> Result<InstalledPackageRecord, GreaseInstallError> {
    let client = FsRegistryClient;
    let resolved = registry::resolve_package(config, &client, package, source_override)?;
    let registry_cfg = config
        .registries
        .iter()
        .find(|entry| entry.name == resolved.registry_name && entry.url == resolved.registry_url)
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package.to_string()))?;
    let entry = find_registry_entry(registry_cfg, package)?;

    let package_dir = entry
        .package_dir
        .clone()
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package.to_string()))?;

    let payload = package_payload_bytes(&package_dir)?;
    let signature_hex = entry
        .signature_hex
        .clone()
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package.to_string()))?;
    let signature_bytes = decode_hex(&signature_hex)?;
    let digest_hex = entry
        .digest_hex
        .clone()
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package.to_string()))?;
    let signature_metadata = entry
        .signature_metadata
        .clone()
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package.to_string()))?;
    let transparency_log_id = entry
        .transparency_log_id
        .clone()
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package.to_string()))?;
    let transparency_entry = entry
        .transparency_entry
        .clone()
        .ok_or_else(|| GreaseInstallError::MissingMetadata(package.to_string()))?;
    let artifact = PackageArtifact {
        payload: &payload,
        expected_digest_hex: &digest_hex,
        signature: SignatureMaterial {
            metadata: signature_metadata.as_bytes(),
            signature_bytes: &signature_bytes,
        },
        transparency: Some(TransparencyProof {
            log_id: &transparency_log_id,
            entry: transparency_entry.as_bytes(),
        }),
    };

    validate_trust(
        &artifact,
        &DigestSignatureVerifier,
        &StrictTransparencyVerifier,
    )?;

    let approval = validate_capability_approval(interactive, Some(explicit_approval))?;
    match approval {
        CapabilityApprovalResult::Approved => {}
        CapabilityApprovalResult::Pending | CapabilityApprovalResult::Denied => {
            return Err(GreaseInstallError::CapabilityDenied(package.to_string()));
        }
    }

    let mut inventory = load_inventory_from(data_dir)?;
    if inventory.iter().any(|item| item.package == package) {
        return Err(GreaseInstallError::AlreadyInstalled(package.to_string()));
    }

    let tx_root = transaction_dir(data_dir)?;
    let tx_bin = tx_root.join("bin");
    let tx_manifests = tx_root.join("manifests");
    copy_dir_contents(bin_dir, &tx_bin)?;
    copy_dir_contents(&manifests_dir(data_dir), &tx_manifests)?;

    let mut existing_names = executable_names_in_dir(&tx_bin)?;
    let mut commands = Vec::new();
    for prompt_file in prompt_files(&package_dir)? {
        let markdown = fs::read_to_string(&prompt_file)?;
        let parsed = parse_prompt_markdown(&markdown).map_err(|err| {
            GreaseInstallError::ManifestRejected {
                package: package.to_string(),
                executable: prompt_file.display().to_string(),
                reason: err.to_string(),
            }
        })?;
        let artifact =
            derive_prompt_artifact(&parsed.spec, &parsed.body, &prompt_file, &existing_names)
                .map_err(|err| GreaseInstallError::ManifestRejected {
                    package: package.to_string(),
                    executable: prompt_file.display().to_string(),
                    reason: err.to_string(),
                })?;

        let command_name = artifact.command_name.clone();
        let command_path = tx_bin.join(&command_name);
        fs::create_dir_all(command_path.parent().expect("command parent"))?;
        fs::write(&command_path, artifact.content)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&command_path)?.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&command_path, perms)?;
        }

        let mut manifest = CommandManifest::builder(
            &command_name,
            format!("Derived executable for package {}", package),
        );
        manifest.execution_scope = ExecutionScope::Subprocess;
        fs::create_dir_all(&tx_manifests)?;
        fs::write(
            tx_manifests.join(format!("{command_name}.json")),
            serde_json::to_string_pretty(&manifest)
                .map_err(|err| std::io::Error::other(err.to_string()))?
                + "\n",
        )?;

        existing_names.insert(command_name.clone());
        commands.push(command_name);
    }

    if commands.is_empty() {
        return Err(GreaseInstallError::ManifestRejected {
            package: package.to_string(),
            executable: package_dir.display().to_string(),
            reason: "manifest required for at least one executable".to_string(),
        });
    }

    let record = InstalledPackageRecord {
        package: package.to_string(),
        package_id: entry
            .package_id
            .unwrap_or_else(|| format!("{}-{}", package, resolved.version)),
        version: resolved.version,
        source: resolved.registry_name,
        commands,
    };
    inventory.push(record.clone());
    save_inventory_to(&tx_root, &inventory)?;

    commit_transaction(&tx_root, data_dir, bin_dir)?;
    Ok(record)
}

fn remove_package(
    package: &str,
    data_dir: &Path,
    bin_dir: &Path,
) -> Result<(), GreaseInstallError> {
    let mut inventory = load_inventory_from(data_dir)?;
    let Some((index, record)) = inventory
        .iter()
        .enumerate()
        .find(|(_, item)| item.package == package)
        .map(|(idx, item)| (idx, item.clone()))
    else {
        return Err(GreaseInstallError::NotInstalled(package.to_string()));
    };

    let tx_root = transaction_dir(data_dir)?;
    let tx_bin = tx_root.join("bin");
    let tx_manifests = tx_root.join("manifests");
    copy_dir_contents(bin_dir, &tx_bin)?;
    copy_dir_contents(&manifests_dir(data_dir), &tx_manifests)?;

    for command in &record.commands {
        let command_path = tx_bin.join(command);
        if command_path.exists() {
            fs::remove_file(command_path)?;
        }
        let manifest_path = tx_manifests.join(format!("{command}.json"));
        if manifest_path.exists() {
            fs::remove_file(manifest_path)?;
        }
    }

    inventory.remove(index);
    save_inventory_to(&tx_root, &inventory)?;
    commit_transaction(&tx_root, data_dir, bin_dir)?;
    Ok(())
}

fn commit_transaction(
    tx_root: &Path,
    data_dir: &Path,
    bin_dir: &Path,
) -> Result<(), GreaseInstallError> {
    fs::create_dir_all(data_dir)?;

    let tx_bin = tx_root.join("bin");
    let tx_manifests = tx_root.join("manifests");
    let target_manifests = manifests_dir(data_dir);

    swap_dir(&tx_bin, bin_dir)?;
    swap_dir(&tx_manifests, &target_manifests)?;

    let tx_inventory = inventory_path_for_data_dir(tx_root);
    let target_inventory = inventory_path_for_data_dir(data_dir);
    if let Some(parent) = target_inventory.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(tx_inventory, target_inventory)?;

    fs::remove_dir_all(tx_root).ok();
    Ok(())
}

fn swap_dir(staged: &Path, target: &Path) -> Result<(), GreaseInstallError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    let next = target.with_extension("grease-next");
    let backup = target.with_extension("grease-prev");
    if next.exists() {
        fs::remove_dir_all(&next)?;
    }
    if backup.exists() {
        fs::remove_dir_all(&backup)?;
    }

    fs::rename(staged, &next)?;
    if target.exists() {
        fs::rename(target, &backup)?;
    }
    fs::rename(&next, target)?;
    if backup.exists() {
        fs::remove_dir_all(backup)?;
    }
    Ok(())
}

fn transaction_dir(data_dir: &Path) -> Result<PathBuf, GreaseInstallError> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tx_root = data_dir.join("transactions").join(format!("tx-{ts}"));
    fs::create_dir_all(&tx_root)?;
    Ok(tx_root)
}

fn copy_dir_contents(src: &Path, dst: &Path) -> Result<(), GreaseInstallError> {
    fs::create_dir_all(dst)?;
    if !src.exists() {
        return Ok(());
    }

    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_contents(&src_path, &dst_path)?;
        } else {
            if let Some(parent) = dst_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn executable_names_in_dir(dir: &Path) -> Result<BTreeSet<String>, GreaseInstallError> {
    let mut names = BTreeSet::new();
    if !dir.exists() {
        return Ok(names);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && let Some(name) = entry.file_name().to_str()
        {
            names.insert(name.to_string());
        }
    }
    Ok(names)
}

fn prompt_files(dir: &Path) -> Result<Vec<PathBuf>, GreaseInstallError> {
    let mut files = Vec::new();
    gather_prompt_files(dir, &mut files)?;
    files.sort();
    Ok(files)
}

fn gather_prompt_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), GreaseInstallError> {
    if !dir.exists() {
        return Ok(());
    }

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            gather_prompt_files(&path, files)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            files.push(path);
        }
    }
    Ok(())
}

fn package_payload_bytes(package_dir: &Path) -> Result<Vec<u8>, GreaseInstallError> {
    let files = prompt_files(package_dir)?;
    let mut payload = Vec::new();
    for file in files {
        payload.extend(fs::read(file)?);
    }
    Ok(payload)
}

fn decode_hex(input: &str) -> Result<Vec<u8>, GreaseInstallError> {
    if !input.len().is_multiple_of(2) {
        return Err(GreaseInstallError::InvalidSignatureHex);
    }
    let mut out = Vec::with_capacity(input.len() / 2);
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_val(bytes[i]).ok_or(GreaseInstallError::InvalidSignatureHex)?;
        let lo = hex_val(bytes[i + 1]).ok_or(GreaseInstallError::InvalidSignatureHex)?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn install_package_for_test(
    package: &str,
    registry_url: &str,
    data_dir: &Path,
    bin_dir: &Path,
) -> Result<InstalledPackageRecord, GreaseInstallError> {
    let mut config = GreaseConfig::default();
    config.registries.push(RegistryConfig {
        name: "test".to_string(),
        url: registry_url.to_string(),
    });
    install_package(
        &mut config,
        package,
        Some(registry_url),
        true,
        false,
        data_dir,
        bin_dir,
    )
}

pub fn install_package_with_approval_for_test(
    package: &str,
    registry_url: &str,
    data_dir: &Path,
    bin_dir: &Path,
    explicit_approval: bool,
    interactive: bool,
) -> Result<InstalledPackageRecord, GreaseInstallError> {
    let mut config = GreaseConfig::default();
    config.registries.push(RegistryConfig {
        name: "test".to_string(),
        url: registry_url.to_string(),
    });
    install_package(
        &mut config,
        package,
        Some(registry_url),
        explicit_approval,
        interactive,
        data_dir,
        bin_dir,
    )
}

pub fn render_capability_disclosure_for_test(capabilities: &[String]) -> String {
    render_capability_disclosure(capabilities)
}

pub fn remove_package_for_test(
    package: &str,
    data_dir: &Path,
    bin_dir: &Path,
) -> Result<(), GreaseInstallError> {
    remove_package(package, data_dir, bin_dir)
}

pub fn list_installed_for_test(
    data_dir: &Path,
) -> Result<Vec<InstalledPackageRecord>, GreaseInstallError> {
    load_inventory_from(data_dir).map_err(GreaseInstallError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_registry_human_and_json_output() {
        let rows = vec![RegistryConfig {
            name: "default".to_string(),
            url: "file:///tmp/registry".to_string(),
        }];

        let human = format_registry_output(&rows, false).expect("human output");
        assert!(human.contains("NAME"));
        assert!(human.contains("default"));

        let json = format_registry_output(&rows, true).expect("json output");
        assert!(json.contains("\"name\": \"default\""));
    }

    #[test]
    fn format_search_human_and_json_output() {
        let rows = vec![PackageSummary {
            name: "hello".to_string(),
            version: "1.0.0".to_string(),
            registry_name: "default".to_string(),
            registry_url: "file:///tmp/registry".to_string(),
        }];

        let human = format_search_output(&rows, false).expect("human output");
        assert!(human.contains("PACKAGE"));
        assert!(human.contains("hello"));

        let json = format_search_output(&rows, true).expect("json output");
        assert!(json.contains("\"name\": \"hello\""));
    }

    #[test]
    fn format_installed_human_and_json_output() {
        let rows = vec![InstalledPackageRecord {
            package: "acme/hello".to_string(),
            package_id: "sha256:abc".to_string(),
            version: "1.0.0".to_string(),
            source: "default".to_string(),
            commands: vec!["hello".to_string()],
        }];

        let human = format_installed_output(&rows, false).expect("human output");
        assert!(human.contains("PACKAGE"));
        assert!(human.contains("acme/hello"));

        let json = format_installed_output(&rows, true).expect("json output");
        assert!(json.contains("\"package\": \"acme/hello\""));
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn save_and_load_inventory_roundtrip() {
        let tmp = tempfile::TempDir::new().expect("tmp dir");
        let data_dir = tmp.path().join("data");

        let rows = vec![InstalledPackageRecord {
            package: "acme/hello".to_string(),
            package_id: "sha256:abc".to_string(),
            version: "1.0.0".to_string(),
            source: "default".to_string(),
            commands: vec!["hello".to_string()],
        }];

        save_inventory_to(&data_dir, &rows).expect("save inventory");
        let loaded = load_inventory_from(&data_dir).expect("load inventory");
        assert_eq!(loaded, rows);
    }
}
