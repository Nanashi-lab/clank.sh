use clank_core::shell::expand_history_recall;

#[test]
fn double_bang_replays_last() {
    let history = vec!["echo one".to_string(), "echo two".to_string()];
    let expanded = expand_history_recall(&history, "!!").expect("recall should resolve");
    assert_eq!(expanded, Some("echo two".to_string()));
}

#[test]
fn bang_n_replays_index() {
    let history = vec![
        "echo alpha".to_string(),
        "echo beta".to_string(),
        "echo gamma".to_string(),
    ];
    let expanded = expand_history_recall(&history, "!2").expect("index recall should resolve");
    assert_eq!(expanded, Some("echo beta".to_string()));
}

#[test]
fn history_recall_out_of_range_returns_error() {
    let history = vec!["echo only".to_string()];
    let err = expand_history_recall(&history, "!9").expect_err("out-of-range must error");
    assert!(err.contains("event not found"));
}
