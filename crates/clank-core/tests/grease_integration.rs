#![cfg(not(target_arch = "wasm32"))]

use clank_builtins::grease_cmd::{
    install_package_for_test, list_installed_for_test, remove_package_for_test,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

fn write_registry_with_package(
    registry_dir: &Path,
    package_name: &str,
    package_dir: &Path,
    transparency_log_id: &str,
    transparency_entry: &str,
) {
    fs::create_dir_all(registry_dir).expect("create registry dir");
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
                "package_id": "pkg-hello-1.0.0",
                "package_dir": package_dir,
                "digest_hex": digest_hex,
                "signature_hex": signature_hex,
                "signature_metadata": signature_metadata,
                "transparency_log_id": transparency_log_id,
                "transparency_entry": transparency_entry,
                "capabilities": []
            }
        ]
    });
    fs::write(
        index_path,
        serde_json::to_string_pretty(&payload).expect("serialize index") + "\n",
    )
    .expect("write registry index");
}

fn package_payload_bytes(package_dir: &Path) -> Vec<u8> {
    fn gather(dir: &Path, files: &mut Vec<PathBuf>) {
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

fn write_prompt(package_dir: &Path, rel_path: &str, frontmatter_name: Option<&str>) -> PathBuf {
    let prompt_path = package_dir.join(rel_path);
    fs::create_dir_all(prompt_path.parent().expect("prompt parent")).expect("mkdir prompt parent");
    let frontmatter = match frontmatter_name {
        Some(name) => format!("---\nname: {name}\n---\n"),
        None => "---\ndescription: missing name\n---\n".to_string(),
    };
    fs::write(
        prompt_path.clone(),
        format!("{frontmatter}Hello {{name}}\n"),
    )
    .expect("write prompt");
    prompt_path
}

fn write_prompt_without_frontmatter(package_dir: &Path, rel_path: &str, body: &str) -> PathBuf {
    let prompt_path = package_dir.join(rel_path);
    fs::create_dir_all(prompt_path.parent().expect("prompt parent")).expect("mkdir prompt parent");
    fs::write(prompt_path.clone(), body).expect("write prompt");
    prompt_path
}

#[test]
fn install_success_updates_inventory_and_list_results() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-hello");
    fs::create_dir_all(&package_dir).expect("create package dir");

    write_prompt(&package_dir, "hello.md", Some("hello"));
    write_registry_with_package(
        &registry_dir,
        "acme/hello",
        &package_dir,
        "test-log",
        "test-log:ok",
    );

    install_package_for_test(
        "acme/hello",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
    )
    .expect("install should succeed");

    let installed = list_installed_for_test(&data_dir).expect("list installed");
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].package, "acme/hello");
    assert!(bin_dir.join("hello").exists());
}

#[test]
fn install_no_frontmatter_prompt_uses_filename_fallback_command() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-fallback");
    fs::create_dir_all(&package_dir).expect("create package dir");

    write_prompt_without_frontmatter(&package_dir, "Daily Brief.md", "Hello from fallback\n");
    write_registry_with_package(
        &registry_dir,
        "acme/fallback",
        &package_dir,
        "test-log",
        "test-log:ok",
    );

    install_package_for_test(
        "acme/fallback",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
    )
    .expect("install without frontmatter should succeed");

    let installed = list_installed_for_test(&data_dir).expect("list installed");
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].commands, vec!["daily-brief".to_string()]);
    assert!(bin_dir.join("daily-brief").exists());
}

#[test]
fn failed_install_keeps_existing_bin_dir_unchanged() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-bad");

    fs::create_dir_all(&package_dir).expect("create package dir");
    fs::create_dir_all(&bin_dir).expect("create bin dir");
    fs::write(
        bin_dir.join("existing"),
        "#!/usr/bin/env bash\necho existing\n",
    )
    .expect("seed existing executable");

    write_prompt(&package_dir, "bad.md", None);
    write_registry_with_package(
        &registry_dir,
        "acme/bad",
        &package_dir,
        "test-log",
        "test-log:ok",
    );

    let err = install_package_for_test(
        "acme/bad",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
    )
    .expect_err("install should fail when prompt manifest is invalid");

    assert!(err.to_string().contains("manifest"));
    assert!(bin_dir.join("existing").exists());
    assert!(!bin_dir.join("bad").exists());
}

#[test]
fn remove_deletes_artifacts_and_inventory_entry() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-hello");

    fs::create_dir_all(&package_dir).expect("create package dir");
    write_prompt(&package_dir, "hello.md", Some("hello"));
    write_registry_with_package(
        &registry_dir,
        "acme/hello",
        &package_dir,
        "test-log",
        "test-log:ok",
    );

    install_package_for_test(
        "acme/hello",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
    )
    .expect("install should succeed");
    remove_package_for_test("acme/hello", &data_dir, &bin_dir).expect("remove should succeed");

    let installed = list_installed_for_test(&data_dir).expect("list installed");
    assert!(installed.is_empty());
    assert!(!bin_dir.join("hello").exists());
}

#[test]
fn missing_manifest_rejection_is_explicit() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-invalid");

    fs::create_dir_all(&package_dir).expect("create package dir");
    write_prompt(&package_dir, "invalid.md", None);
    write_registry_with_package(
        &registry_dir,
        "acme/invalid",
        &package_dir,
        "test-log",
        "test-log:ok",
    );

    let err = install_package_for_test(
        "acme/invalid",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
    )
    .expect_err("invalid manifest package must be rejected");

    assert!(err.to_string().contains("manifest"));
}
