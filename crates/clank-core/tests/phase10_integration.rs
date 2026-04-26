//! Phase 10 integration coverage.
//! Native run: `cargo test -p clank-core --test phase10_integration`
//! Wasm run: `cargo test -p clank-core --test phase10_integration --target wasm32-wasip2`

use clank_ai::tool_use::generate_tool_definitions;
use clank_builtins::grease_cmd::{install_package_for_test, remove_package_for_test};
use clank_core::completion::{CompletionEngine, CompletionRequest};
use clank_core::execution::execute_command;
use sha2::{Digest, Sha256};
use std::fs;
#[cfg(not(target_family = "wasm"))]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static TEST_MUTEX: Mutex<()> = Mutex::new(());

fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
        clank_transcript::init_transcript(clank_transcript::TranscriptConfig::default());
    });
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

fn write_registry_with_package(registry_dir: &Path, package_name: &str, package_dir: &Path) {
    write_registry_with_package_capabilities(registry_dir, package_name, package_dir, &[]);
}

fn write_registry_with_package_capabilities(
    registry_dir: &Path,
    package_name: &str,
    package_dir: &Path,
    capabilities: &[&str],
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
                "package_id": format!("{package_name}-1.0.0"),
                "package_dir": package_dir,
                "digest_hex": digest_hex,
                "signature_hex": signature_hex,
                "signature_metadata": signature_metadata,
                "transparency_log_id": "test-log",
                "transparency_entry": "test-log:ok",
                "capabilities": capabilities
            }
        ]
    });
    fs::write(
        index_path,
        serde_json::to_string_pretty(&payload).expect("serialize index") + "\n",
    )
    .expect("write registry index");
}

fn write_prompt(package_dir: &Path, rel_path: &str, markdown: &str) {
    let prompt_path = package_dir.join(rel_path);
    fs::create_dir_all(prompt_path.parent().expect("prompt parent")).expect("create prompt parent");
    fs::write(prompt_path, markdown).expect("write prompt");
}

#[cfg(not(target_family = "wasm"))]
fn write_executable(path: &Path, script: &str) {
    fs::write(path, script).expect("write executable script");
    let mut perms = fs::metadata(path).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).expect("set executable permissions");
}

#[cfg(not(target_family = "wasm"))]
fn command_with_fake_runtime(command_path: &Path, fake_bin_dir: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(command_path);
    let host_path = std::env::var("PATH").unwrap_or_default();
    cmd.env("PATH", format!("{}:{host_path}", fake_bin_dir.display()));
    cmd
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn installed_non_parameterized_prompt_executes_via_shebang_then_remove_cleans_up() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let fake_bin_dir = tmp.path().join("fake-bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-hello");

    fs::create_dir_all(&package_dir).expect("create package dir");
    fs::create_dir_all(&fake_bin_dir).expect("create fake bin dir");
    write_prompt(
        &package_dir,
        "hello.md",
        "---\nname: hello-prompt\n---\nHello from prompt\n",
    );
    write_registry_with_package(&registry_dir, "acme/hello", &package_dir);

    write_executable(
        &fake_bin_dir.join("ask"),
        "#!/usr/bin/env bash\nif [[ -f \"${1:-}\" ]]; then\n  cat \"$1\"\nelse\n  printf \"%s\\n\" \"${1:-}\"\nfi\n",
    );

    install_package_for_test(
        "acme/hello",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
    )
    .expect("install should succeed");

    let hello_cmd = bin_dir.join("hello-prompt");
    assert!(hello_cmd.exists(), "installed command should exist");

    let output = command_with_fake_runtime(&hello_cmd, &fake_bin_dir)
        .output()
        .expect("run installed prompt command");
    assert!(
        output.status.success(),
        "non-parameterized prompt should execute"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Hello from prompt"),
        "expected rendered prompt body in ask input"
    );

    remove_package_for_test("acme/hello", &data_dir, &bin_dir).expect("remove should succeed");
    assert!(
        !hello_cmd.exists(),
        "remove should delete installed command"
    );
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn installed_parameterized_prompt_prompts_for_missing_required_argument() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let fake_bin_dir = tmp.path().join("fake-bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-plan");

    fs::create_dir_all(&package_dir).expect("create package dir");
    fs::create_dir_all(&fake_bin_dir).expect("create fake bin dir");
    write_prompt(
        &package_dir,
        "plan.md",
        "---\nname: plan-review\narguments:\n  - name: topic\n    required: true\n---\nPlan for {{topic}}\n",
    );
    write_registry_with_package(&registry_dir, "acme/plan", &package_dir);

    write_executable(
        &fake_bin_dir.join("ask"),
        "#!/usr/bin/env bash\nprintf \"%s\\n\" \"$1\"\n",
    );
    write_executable(
        &fake_bin_dir.join("prompt-user"),
        "#!/usr/bin/env bash\nprintf \"%s\" \"${CLANK_FAKE_PROMPT_USER_RESPONSE:-}\"\n",
    );

    install_package_for_test(
        "acme/plan",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
    )
    .expect("install should succeed");

    let plan_cmd = bin_dir.join("plan-review");
    assert!(plan_cmd.exists(), "installed command should exist");

    let output = command_with_fake_runtime(&plan_cmd, &fake_bin_dir)
        .env("CLANK_PROMPT_USER_TEST_INPUT", "1")
        .env("CLANK_FAKE_PROMPT_USER_RESPONSE", "roadmap")
        .output()
        .expect("run parameterized installed prompt");
    assert!(
        output.status.success(),
        "parameterized prompt should execute with missing-arg fallback"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Plan for roadmap"),
        "expected prompt-user fallback value to be injected into rendered prompt, got: {stdout}"
    );
}

#[cfg(not(target_family = "wasm"))]
#[tokio::test(flavor = "current_thread")]
async fn capability_deny_aborts_install_and_leaves_no_artifacts() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    init_globals();

    let tmp = tempfile::TempDir::new().expect("tempdir");
    let home_dir = tmp.path().join("home");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-deny");
    fs::create_dir_all(&home_dir).expect("home dir");
    fs::create_dir_all(&package_dir).expect("create package dir");

    write_prompt(
        &package_dir,
        "deny.md",
        "---\nname: denied-cmd\n---\nShould not install\n",
    );
    write_registry_with_package_capabilities(
        &registry_dir,
        "acme/deny",
        &package_dir,
        &["net.http"],
    );

    let stderr_path = tmp.path().join("deny-install.stderr");

    unsafe {
        std::env::set_var("HOME", &home_dir);
        std::env::set_var("CLANK_GREASE_DATA_DIR", &data_dir);
        std::env::set_var("CLANK_GREASE_BIN_DIR", &bin_dir);
        std::env::set_var("CLANK_GREASE_TEST_INTERACTIVE", "0");
    }

    clank_process::reset_process_table_for_testing();
    clank_process::init_process_table();
    let mut shell = clank_core::create_shell()
        .await
        .expect("shell should create");
    let params = shell.default_exec_params();

    let add_registry = execute_command(
        &mut shell,
        &format!(
            "grease registry add file://{} --name local",
            registry_dir.display()
        ),
        &params,
    )
    .await
    .expect("registry add should run");
    assert!(add_registry.is_success(), "registry add should succeed");

    let denied = execute_command(
        &mut shell,
        &format!(
            "grease install acme/deny --source local 2> {}",
            stderr_path.display()
        ),
        &params,
    )
    .await
    .expect("install command should run");
    assert!(
        !denied.is_success(),
        "install without explicit approval should fail"
    );

    let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
    assert!(
        stderr.contains("Requested capabilities"),
        "install output should disclose capability block, got: {stderr}"
    );
    assert!(
        stderr.contains("net.http"),
        "install output should include capability names, got: {stderr}"
    );

    unsafe {
        std::env::remove_var("HOME");
        std::env::remove_var("CLANK_GREASE_DATA_DIR");
        std::env::remove_var("CLANK_GREASE_BIN_DIR");
        std::env::remove_var("CLANK_GREASE_TEST_INTERACTIVE");
    }

    assert!(
        fs::read_dir(&bin_dir)
            .map(|mut it| it.next().is_none())
            .unwrap_or(true),
        "denied install should not create executable artifacts"
    );
    assert!(
        !data_dir.join("installed.json").exists(),
        "denied install should not create inventory"
    );
}

#[cfg(not(target_family = "wasm"))]
#[tokio::test(flavor = "current_thread")]
async fn capability_approved_install_discloses_then_commits_artifacts() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    init_globals();

    let tmp = tempfile::TempDir::new().expect("tempdir");
    let home_dir = tmp.path().join("home");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-approve");
    fs::create_dir_all(&home_dir).expect("home dir");
    fs::create_dir_all(&package_dir).expect("create package dir");

    write_prompt(
        &package_dir,
        "allow.md",
        "---\nname: allowed-cmd\n---\nShould install\n",
    );
    write_registry_with_package_capabilities(
        &registry_dir,
        "acme/allow",
        &package_dir,
        &["filesystem.write", "net.http"],
    );

    let stderr_path = tmp.path().join("allow-install.stderr");

    unsafe {
        std::env::set_var("HOME", &home_dir);
        std::env::set_var("CLANK_GREASE_DATA_DIR", &data_dir);
        std::env::set_var("CLANK_GREASE_BIN_DIR", &bin_dir);
    }

    clank_process::reset_process_table_for_testing();
    clank_process::init_process_table();
    let mut shell = clank_core::create_shell()
        .await
        .expect("shell should create");
    let params = shell.default_exec_params();

    let add_registry = execute_command(
        &mut shell,
        &format!(
            "grease registry add file://{} --name local",
            registry_dir.display()
        ),
        &params,
    )
    .await
    .expect("registry add should run");
    assert!(add_registry.is_success(), "registry add should succeed");

    let approved = execute_command(
        &mut shell,
        &format!(
            "grease install acme/allow --source local --yes 2> {}",
            stderr_path.display()
        ),
        &params,
    )
    .await
    .expect("install command should run");
    assert!(
        approved.is_success(),
        "explicit approval should install package"
    );

    let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
    assert!(stderr.contains("Requested capabilities"));
    assert!(stderr.contains("filesystem.write"));
    assert!(stderr.contains("net.http"));

    unsafe {
        std::env::remove_var("HOME");
        std::env::remove_var("CLANK_GREASE_DATA_DIR");
        std::env::remove_var("CLANK_GREASE_BIN_DIR");
    }

    assert!(bin_dir.join("allowed-cmd").exists());
    assert!(data_dir.join("installed.json").exists());
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn install_surfaces_command_in_completion_and_tool_definitions() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("data");
    let bin_dir = tmp.path().join("bin");
    let registry_dir = tmp.path().join("registry");
    let package_dir = tmp.path().join("pkg-tool");
    fs::create_dir_all(&package_dir).expect("create package dir");

    write_prompt(
        &package_dir,
        "tool.md",
        "---\nname: tool-surface-cmd\n---\nExpose me as a tool\n",
    );
    write_registry_with_package(&registry_dir, "acme/tool", &package_dir);

    install_package_for_test(
        "acme/tool",
        &format!("file://{}", registry_dir.display()),
        &data_dir,
        &bin_dir,
    )
    .expect("install should succeed");

    unsafe {
        std::env::set_var("CLANK_GREASE_DATA_DIR", &data_dir);
        std::env::set_var("CLANK_GREASE_BIN_DIR", &bin_dir);
    }

    let engine = CompletionEngine::new();
    let completion = engine.complete(&CompletionRequest {
        line: "tool".to_string(),
        cursor: 4,
        tab_count: 2,
    });
    let completion_values: Vec<String> = completion
        .candidates
        .iter()
        .map(|c| c.value.clone())
        .collect();
    assert!(
        completion_values
            .iter()
            .any(|name| name == "tool-surface-cmd"),
        "completion should include installed command"
    );

    let empty_registry = clank_manifest::ManifestRegistry::new();
    let tools = generate_tool_definitions(&empty_registry);
    assert!(
        tools.iter().any(|tool| tool.name == "tool-surface-cmd"),
        "tool definitions should include installed command manifest"
    );

    unsafe {
        std::env::remove_var("CLANK_GREASE_DATA_DIR");
        std::env::remove_var("CLANK_GREASE_BIN_DIR");
    }
}

#[cfg(target_family = "wasm")]
#[tokio::test(flavor = "current_thread")]
async fn wasm_core_invariants() {
    init_globals();
    let engine = CompletionEngine::new().with_path_executables(vec!["ask".to_string()]);
    let result = engine.complete(&CompletionRequest {
        line: "a".to_string(),
        cursor: 1,
        tab_count: 2,
    });
    assert!(result.preserve_input);
}
