use clank_process::{Pid, PidAllocator};

#[test]
fn allocator_starts_at_2() {
    let alloc = PidAllocator::new();
    assert_eq!(alloc.allocate(), Pid(2));
}

#[test]
fn allocator_is_monotonically_increasing() {
    let alloc = PidAllocator::new();
    let mut prev = alloc.allocate();
    for _ in 1..100 {
        let next = alloc.allocate();
        assert!(next > prev, "PID {next} should be greater than {prev}");
        prev = next;
    }
}

#[test]
fn allocate_100_pids_all_unique_and_gte_2() {
    let alloc = PidAllocator::new();
    let pids: Vec<Pid> = (0..100).map(|_| alloc.allocate()).collect();
    let set: std::collections::HashSet<Pid> = pids.iter().copied().collect();
    assert_eq!(set.len(), 100, "All 100 PIDs should be unique");
    for pid in &pids {
        assert!(pid.0 >= 2, "PID {pid} should be >= 2");
    }
}

#[tokio::test]
async fn concurrent_allocation_no_duplicates() {
    let alloc = std::sync::Arc::new(PidAllocator::new());
    let mut handles = Vec::new();

    for _ in 0..10 {
        let alloc = alloc.clone();
        handles.push(tokio::spawn(async move {
            (0..100).map(|_| alloc.allocate()).collect::<Vec<_>>()
        }));
    }

    let mut all_pids = std::collections::HashSet::new();
    for handle in handles {
        let pids = handle.await.unwrap();
        for pid in pids {
            assert!(all_pids.insert(pid), "Duplicate PID: {pid}");
        }
    }
    assert_eq!(all_pids.len(), 1000, "Should have 1000 unique PIDs");
}

#[test]
fn pid_display() {
    assert_eq!(format!("{}", Pid(42)), "42");
}
