use clank_core::shell::create_options;
#[cfg(not(target_arch = "wasm32"))]
use clank_core::shell::{persist_alias_to_profile, profile_path};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;
use std::sync::Mutex;

static TEST_MUTEX: Mutex<()> = Mutex::new(());

#[test]
fn interactive_options_enable_profile_loading() {
    let _guard = TEST_MUTEX.lock().expect("mutex should lock");
    let opts = create_options(true);
    assert!(!opts.no_profile, "interactive shell should load profile");
    assert!(!opts.no_rc, "interactive shell should load rc");
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn alias_persistence_appends_once_per_session() {
    let _guard = TEST_MUTEX.lock().expect("mutex should lock");
    let tmp = tempfile::tempdir().expect("tempdir should create");
    // SAFETY: test-local process env mutation is isolated to this test process.
    unsafe { std::env::set_var("HOME", tmp.path()) };

    let mut seen = HashSet::new();
    let wrote_first = persist_alias_to_profile("alias ll='ls -la'", &mut seen)
        .expect("first write should succeed");
    let wrote_second = persist_alias_to_profile("alias ll='ls -la'", &mut seen)
        .expect("second write should be deduped");

    assert!(wrote_first, "first alias write should append");
    assert!(!wrote_second, "duplicate alias should not append twice");

    let content = std::fs::read_to_string(profile_path()).expect("profile should exist");
    assert_eq!(
        content.lines().count(),
        1,
        "profile contains one alias line"
    );
    assert_eq!(content.trim(), "alias ll='ls -la'");
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn alias_persistence_survives_restart_fixture() {
    let _guard = TEST_MUTEX.lock().expect("mutex should lock");
    let tmp = tempfile::tempdir().expect("tempdir should create");
    // SAFETY: test-local process env mutation is isolated to this test process.
    unsafe { std::env::set_var("HOME", tmp.path()) };

    let mut first_session = HashSet::new();
    persist_alias_to_profile("alias gs='git status'", &mut first_session)
        .expect("first session write should succeed");

    let mut second_session = HashSet::new();
    let wrote = persist_alias_to_profile("alias gs='git status'", &mut second_session)
        .expect("second session should detect existing alias");
    assert!(!wrote, "existing alias in profile should not duplicate");

    let profile = std::fs::read_to_string(profile_path()).expect("profile should exist");
    assert_eq!(
        profile.lines().collect::<Vec<_>>(),
        vec!["alias gs='git status'"]
    );
}
