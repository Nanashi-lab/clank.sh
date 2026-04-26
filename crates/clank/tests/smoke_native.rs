//! Smoke tests for the native clank binary.
//!
//! These tests build and run the clank binary as a subprocess,
//! verifying end-to-end behavior on the native target.

#[cfg(not(target_family = "wasm"))]
mod native {
    use std::process::Command;

    /// Build the clank binary once for all tests in this module.
    fn cargo_build_clank() {
        let status = Command::new("cargo")
            .args(["build", "-p", "clank"])
            .status()
            .expect("failed to run cargo build");
        assert!(status.success(), "cargo build -p clank failed");
    }

    fn clank_binary_path() -> std::path::PathBuf {
        // Walk up from CARGO_MANIFEST_DIR to find target/debug/clank
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let workspace_root = std::path::Path::new(manifest_dir)
            .parent() // crates/
            .and_then(|p| p.parent()) // workspace root
            .expect("could not find workspace root");
        workspace_root.join("target").join("debug").join("clank")
    }

    #[test]
    fn echo_hello() {
        cargo_build_clank();
        let output = Command::new(clank_binary_path())
            .args(["-c", "echo hello"])
            .output()
            .expect("failed to run clank");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("hello"),
            "expected stdout to contain 'hello', got: {stdout}"
        );
        assert!(output.status.success(), "clank -c 'echo hello' failed");
    }

    #[test]
    fn clank_info_native() {
        cargo_build_clank();
        let output = Command::new(clank_binary_path())
            .args(["-c", "clank info"])
            .output()
            .expect("failed to run clank");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("clank"),
            "expected stdout to contain 'clank', got: {stdout}"
        );
        assert!(
            stdout.contains("native"),
            "expected stdout to contain 'native', got: {stdout}"
        );
    }
}
