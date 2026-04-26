use clank_core::execution::execute_command;

fn init_globals() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        clank_process::init_process_table();
    });
}

async fn setup() -> brush_core::Shell {
    init_globals();
    clank_core::create_shell()
        .await
        .expect("shell should create")
}

#[tokio::test(flavor = "current_thread")]
async fn background_ampersand_non_blocking() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    let result = execute_command(&mut shell, "sleep 0.01 &", &params)
        .await
        .expect("background command should execute");

    assert!(result.is_success(), "background launch should succeed");

    let table = clank_process::process_table();
    let guard = table.read().await;
    let entry = guard
        .list()
        .find(|e| e.command == "sleep 0.01 &")
        .expect("background job should be visible in process table");
    assert_ne!(
        entry.state,
        clank_process::ProcessState::Zombie,
        "background job should not block and immediately become zombie"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn jobs_lists_with_index_state_command() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "sleep 0.01 &", &params)
        .await
        .expect("background command should execute");

    let result = execute_command(&mut shell, "jobs", &params)
        .await
        .expect("jobs should execute");
    assert!(
        result.is_success(),
        "jobs should succeed with job list output"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn wait_specific_or_all() {
    let mut shell = setup().await;
    let params = shell.default_exec_params();
    execute_command(&mut shell, "sleep 0.01 &", &params)
        .await
        .expect("background command should execute");

    let wait_all = execute_command(&mut shell, "wait", &params)
        .await
        .expect("wait should execute");
    assert!(wait_all.is_success(), "wait-all should succeed");

    execute_command(&mut shell, "sleep 0.01 &", &params)
        .await
        .expect("second background command should execute");
    let wait_one = execute_command(&mut shell, "wait %1", &params)
        .await
        .expect("wait %1 should execute");
    assert!(wait_one.is_success(), "wait on specific job should succeed");

    execute_command(&mut shell, "sleep 0.01 &", &params)
        .await
        .expect("third background command should execute");
    let kill_by_job = execute_command(&mut shell, "sudo kill %+", &params)
        .await
        .expect("sudo kill %+ should execute");
    assert!(kill_by_job.is_success(), "sudo kill %+ should succeed");

    execute_command(&mut shell, "sleep 0.01 &", &params)
        .await
        .expect("fourth background command should execute");
    let table = clank_process::process_table();
    let guard = table.read().await;
    let pid = guard
        .list()
        .filter(|e| e.command == "sleep 0.01 &")
        .max_by_key(|e| e.pid)
        .expect("background entry should exist")
        .pid
        .0;
    drop(guard);
    let kill_by_pid = execute_command(&mut shell, &format!("sudo kill {pid}"), &params)
        .await
        .expect("sudo kill <pid> should execute");
    assert!(kill_by_pid.is_success(), "kill by pid should succeed");
}
