use clank_vfs::log_fs::{LogBuffer, LogEvent};

fn make_event(pid: u32, event: &str) -> LogEvent {
    LogEvent {
        ts: "2026-03-22T00:00:00Z".to_string(),
        pid,
        ppid: 1,
        event: event.to_string(),
        payload: serde_json::json!({"cmd": "test"}),
    }
}

#[test]
fn push_and_len() {
    let mut buf = LogBuffer::new(100);
    assert_eq!(buf.len(), 0);
    assert!(buf.is_empty());

    buf.push(make_event(1, "exec"));
    assert_eq!(buf.len(), 1);
    assert!(!buf.is_empty());
}

#[test]
fn eviction_at_max_capacity() {
    let mut buf = LogBuffer::new(3);
    buf.push(make_event(1, "first"));
    buf.push(make_event(2, "second"));
    buf.push(make_event(3, "third"));
    assert_eq!(buf.len(), 3);

    // This should evict the oldest (first)
    buf.push(make_event(4, "fourth"));
    assert_eq!(buf.len(), 3);

    let jsonl = buf.to_jsonl();
    assert!(
        !jsonl.contains("\"first\""),
        "oldest event should be evicted"
    );
    assert!(jsonl.contains("\"second\""), "second should remain");
    assert!(jsonl.contains("\"fourth\""), "fourth should be present");
}

#[test]
fn to_jsonl_produces_valid_json_lines() {
    let mut buf = LogBuffer::new(100);
    buf.push(make_event(1, "exec"));
    buf.push(make_event(2, "exit"));

    let jsonl = buf.to_jsonl();
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 2);

    // Each line should be valid JSON
    for line in &lines {
        let parsed: serde_json::Value = serde_json::from_str(line).unwrap();
        assert!(parsed.get("ts").is_some(), "should have ts field");
        assert!(parsed.get("pid").is_some(), "should have pid field");
        assert!(parsed.get("ppid").is_some(), "should have ppid field");
        assert!(parsed.get("event").is_some(), "should have event field");
        assert!(parsed.get("payload").is_some(), "should have payload field");
    }
}

#[test]
fn log_event_serde_roundtrip() {
    let event = make_event(42, "vfs_access");
    let json = serde_json::to_string(&event).unwrap();
    let deserialized: LogEvent = serde_json::from_str(&json).unwrap();
    assert_eq!(event, deserialized);
}

#[test]
fn empty_buffer_to_jsonl() {
    let buf = LogBuffer::new(100);
    let jsonl = buf.to_jsonl();
    assert!(jsonl.is_empty());
}

#[test]
fn log_event_with_complex_payload() {
    let event = LogEvent {
        ts: "2026-03-22T12:00:00Z".to_string(),
        pid: 5,
        ppid: 1,
        event: "exec".to_string(),
        payload: serde_json::json!({
            "cmd": "echo \"hello world\"",
            "args": ["hello world"],
            "exit_code": 0
        }),
    };
    let json = serde_json::to_string(&event).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["payload"]["cmd"], "echo \"hello world\"");
}
