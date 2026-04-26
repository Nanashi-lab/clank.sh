use clank_builtins::grease_cmd::{
    GreaseCommand, InstalledPackageRecord, render_capability_disclosure_for_test,
    render_installed_output, render_registry_output, render_search_output,
};
#[cfg(not(target_arch = "wasm32"))]
use clank_builtins::grease_cmd::{GreaseInstallError, install_package_with_approval_for_test};
use clank_builtins::{builtin_registrations, register_manifests};
use clank_grease::config::RegistryConfig;
use clank_grease::registry::PackageSummary;
use clank_manifest::{ExecutionScope, ManifestProvider};
use clap::Parser;
#[cfg(not(target_arch = "wasm32"))]
use sha2::{Digest, Sha256};
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[test]
fn parse_registry_add_list_remove_and_json_flags() {
    assert!(
        GreaseCommand::try_parse_from([
            "grease",
            "registry",
            "add",
            "--name",
            "default",
            "https://registry.example",
        ])
        .is_ok()
    );

    assert!(GreaseCommand::try_parse_from(["grease", "registry", "list", "--json"]).is_ok());

    assert!(
        GreaseCommand::try_parse_from(
            ["grease", "registry", "remove", "https://registry.example",]
        )
        .is_ok()
    );
}

#[test]
fn parse_search_and_list_with_source_override_and_json() {
    assert!(
        GreaseCommand::try_parse_from([
            "grease", "search", "prompt", "--source", "default", "--json",
        ])
        .is_ok()
    );

    assert!(GreaseCommand::try_parse_from(["grease", "list", "--json"]).is_ok());
    assert!(GreaseCommand::try_parse_from(["grease", "list"]).is_ok());
}

#[test]
fn registry_search_and_list_render_human_and_json_modes() {
    let registries = vec![RegistryConfig {
        name: "default".to_string(),
        url: "file:///tmp/registry".to_string(),
    }];
    let search_rows = vec![PackageSummary {
        name: "acme/hello".to_string(),
        version: "1.0.0".to_string(),
        registry_name: "default".to_string(),
        registry_url: "file:///tmp/registry".to_string(),
    }];
    let installed_rows = vec![InstalledPackageRecord {
        package: "acme/hello".to_string(),
        package_id: "sha256:abc".to_string(),
        version: "1.0.0".to_string(),
        source: "default".to_string(),
        commands: vec!["hello".to_string()],
    }];

    let reg_human = render_registry_output(&registries, false).expect("registry human output");
    let reg_json = render_registry_output(&registries, true).expect("registry json output");
    assert!(reg_human.contains("NAME"));
    assert!(reg_json.contains("\"name\": \"default\""));

    let search_human = render_search_output(&search_rows, false).expect("search human output");
    let search_json = render_search_output(&search_rows, true).expect("search json output");
    assert!(search_human.contains("PACKAGE"));
    assert!(search_json.contains("\"name\": \"acme/hello\""));

    let list_human = render_installed_output(&installed_rows, false).expect("list human output");
    let list_json = render_installed_output(&installed_rows, true).expect("list json output");
    assert!(list_human.contains("PACKAGE"));
    assert!(list_json.contains("\"package\": \"acme/hello\""));
}

#[test]
fn manifest_includes_required_subcommands_and_scope() {
    let manifest = GreaseCommand::manifest();
    assert_eq!(manifest.name, "grease");
    assert_eq!(manifest.execution_scope, ExecutionScope::Subprocess);

    let top_level_names: Vec<&str> = manifest
        .subcommands
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert!(top_level_names.contains(&"install"));
    assert!(top_level_names.contains(&"remove"));
    assert!(top_level_names.contains(&"list"));
    assert!(top_level_names.contains(&"search"));
    assert!(top_level_names.contains(&"registry"));

    let registry = manifest
        .subcommands
        .iter()
        .find(|m| m.name == "registry")
        .expect("registry subcommand must exist");
    let registry_names: Vec<&str> = registry
        .subcommands
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert!(registry_names.contains(&"add"));
    assert!(registry_names.contains(&"list"));
    assert!(registry_names.contains(&"remove"));
}

#[test]
fn grease_is_registered_in_builtin_and_manifest_registries() {
    let builtins = builtin_registrations();
    assert!(builtins.contains_key("grease"));

    clank_manifest::reset_registry_for_testing();
    clank_manifest::init_manifest_registry();
    register_manifests();

    let registry = clank_manifest::manifest_registry();
    let guard = registry.read().expect("manifest registry lock");
    assert!(guard.contains("grease"));
}

#[test]
fn capability_disclosure_render_lists_requested_capabilities() {
    let rendered = render_capability_disclosure_for_test(&[
        "net.http".to_string(),
        "filesystem.write".to_string(),
    ]);
    assert!(
        rendered.contains("Requested capabilities"),
        "disclosure header should be present"
    );
    assert!(rendered.contains("net.http"));
    assert!(rendered.contains("filesystem.write"));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn install_denied_when_interactive_approval_is_false() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-denied");
    fs::create_dir_all(&registry_dir).expect("create registry dir");
    fs::create_dir_all(&package_dir).expect("create package dir");

    fs::write(
        package_dir.join("tool.md"),
        "---\nname: deny-me\n---\nDenied\n",
    )
    .expect("write prompt");

    write_registry_with_capabilities(&registry_dir, "acme/deny", &package_dir, &["net.http"]);

    let err = install_package_with_approval_for_test(
        "acme/deny",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
        false,
        true,
    )
    .expect_err("interactive denial should block installation");

    assert!(matches!(err, GreaseInstallError::CapabilityDenied(_)));
    assert!(!data_dir.join("installed.json").exists());
    assert!(!bin_dir.join("deny-me").exists());
}

#[cfg(not(target_arch = "wasm32"))]
fn write_registry_with_capabilities(
    registry_dir: &Path,
    package_name: &str,
    package_dir: &Path,
    capabilities: &[&str],
) {
    let index_path = registry_dir.join("index.json");
    let payload = package_payload_bytes(package_dir);
    let digest_hex = format!("{:x}", Sha256::digest(&payload));
    let signature_metadata = "metadata";
    let signature_hex = format!("{:x}", Sha256::digest(signature_metadata.as_bytes()));

    let payload = serde_json::json!({
        "packages": [
            {
                "name": package_name,
                "version": "1.0.0",
                "package_id": format!("{package_name}-1.0.0"),
                "package_dir": package_dir,
                "digest_hex": digest_hex,
                "signature_hex": signature_hex,
                "signature_metadata": signature_metadata,
                "transparency_log_id": "test-log",
                "transparency_entry": "test-log:ok",
                "capabilities": capabilities,
            }
        ]
    });

    fs::write(
        index_path,
        serde_json::to_string_pretty(&payload).expect("serialize index") + "\n",
    )
    .expect("write registry index");
}

#[cfg(not(target_arch = "wasm32"))]
fn package_payload_bytes(package_dir: &Path) -> Vec<u8> {
    fn gather(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
        if !dir.exists() {
            return;
        }
        for entry in fs::read_dir(dir).expect("read dir") {
            let entry = entry.expect("read dir entry");
            let path = entry.path();
            if entry.file_type().expect("entry type").is_dir() {
                gather(&path, files);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
                files.push(path);
            }
        }
    }

    let mut files = Vec::new();
    gather(package_dir, &mut files);
    files.sort();

    let mut payload = Vec::new();
    for file in files {
        payload.extend(fs::read(file).expect("read payload file"));
    }
    payload
}
