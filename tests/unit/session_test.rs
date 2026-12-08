use acp_lite::event::AcpEvent;
use acp_lite::event::TokenUsage;
use acp_lite::session::event_writer::EventWriter;
use acp_lite::session::record::{SessionRecord, SessionState};
use acp_lite::session::repository::SessionRepository;

#[test]
fn session_record_new_is_running() {
    let r = SessionRecord::new("s1".into(), "gemini".into(), "/tmp".into());
    assert!(r.is_running());
    assert_eq!(r.state, SessionState::Running);
    assert_eq!(r.turn_count, 1);
}

#[test]
fn session_record_state_transitions() {
    let mut r = SessionRecord::new("s1".into(), "codex".into(), "/tmp".into());

    r.complete();
    assert_eq!(r.state, SessionState::Completed);
    assert!(!r.is_running());

    let mut r2 = SessionRecord::new("s2".into(), "gemini".into(), "/tmp".into());
    r2.fail("timeout".into());
    assert_eq!(r2.state, SessionState::Failed);
    assert_eq!(r2.error.as_deref(), Some("timeout"));

    let mut r3 = SessionRecord::new("s3".into(), "codex".into(), "/tmp".into());
    r3.cancel();
    assert_eq!(r3.state, SessionState::Cancelled);
}

#[test]
fn session_record_add_usage() {
    let mut r = SessionRecord::new("s1".into(), "codex".into(), "/tmp".into());
    r.add_usage(&TokenUsage {
        input_tokens: 100,
        output_tokens: 50,
        cached_tokens: 10,
    });
    r.add_usage(&TokenUsage {
        input_tokens: 200,
        output_tokens: 30,
        cached_tokens: 5,
    });
    assert_eq!(r.total_usage.input_tokens, 300);
    assert_eq!(r.total_usage.output_tokens, 80);
    assert_eq!(r.total_usage.cached_tokens, 15);
}

#[test]
fn repository_crud() {
    let dir = tempfile::tempdir().unwrap();
    let repo = SessionRepository::from_path(dir.path().to_path_buf()).unwrap();

    // Create
    let record = SessionRecord::new("test-1".into(), "gemini".into(), "/tmp".into());
    repo.save(&record).unwrap();
    assert!(repo.exists("test-1"));

    // Read
    let loaded = repo.load("test-1").unwrap();
    assert_eq!(loaded.id, "test-1");
    assert_eq!(loaded.engine, "gemini");

    // List
    let all = repo.list(None, None).unwrap();
    assert_eq!(all.len(), 1);

    // Filter by engine
    let codex = repo.list(Some("codex"), None).unwrap();
    assert!(codex.is_empty());

    // Delete
    repo.delete("test-1").unwrap();
    assert!(!repo.exists("test-1"));
}

#[test]
fn repository_list_filter_state() {
    let dir = tempfile::tempdir().unwrap();
    let repo = SessionRepository::from_path(dir.path().to_path_buf()).unwrap();

    let r1 = SessionRecord::new("s1".into(), "codex".into(), "/tmp".into());
    repo.save(&r1).unwrap();

    let mut r2 = SessionRecord::new("s2".into(), "codex".into(), "/tmp".into());
    r2.complete();
    repo.save(&r2).unwrap();

    let running = repo.list(None, Some(SessionState::Running)).unwrap();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].id, "s1");

    let completed = repo.list(None, Some(SessionState::Completed)).unwrap();
    assert_eq!(completed.len(), 1);
    assert_eq!(completed[0].id, "s2");
}

#[test]
fn repository_atomic_write() {
    let dir = tempfile::tempdir().unwrap();
    let repo = SessionRepository::from_path(dir.path().to_path_buf()).unwrap();

    let record = SessionRecord::new("atomic-test".into(), "gemini".into(), "/tmp".into());
    repo.save(&record).unwrap();

    // Verify no .tmp file remains
    let tmp_path = dir.path().join("atomic-test.json.tmp");
    assert!(!tmp_path.exists());

    // Verify json file exists and is valid
    let loaded = repo.load("atomic-test").unwrap();
    assert_eq!(loaded.id, "atomic-test");
}

#[test]
fn repository_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let repo = SessionRepository::from_path(dir.path().to_path_buf()).unwrap();
    assert!(repo.load("nonexistent").is_err());
}

#[test]
fn event_writer_append() {
    let dir = tempfile::tempdir().unwrap();
    let writer = EventWriter::new(dir.path(), "ew-test");

    let event = AcpEvent::Status {
        text: "hello".to_string(),
        ts: chrono::Utc::now(),
    };
    writer.append(&event).unwrap();
    writer.append(&event).unwrap();

    let content = std::fs::read_to_string(writer.path()).unwrap();
    let lines: Vec<&str> = content.lines().collect();
    assert_eq!(lines.len(), 2);

    // Each line should be valid JSON
    for line in &lines {
        let _: serde_json::Value = serde_json::from_str(line).unwrap();
    }
}

#[test]
fn session_record_serialization_roundtrip() {
    let mut record = SessionRecord::new("rt-1".into(), "codex".into(), "/tmp/test".into());
    record.add_usage(&TokenUsage {
        input_tokens: 42,
        output_tokens: 7,
        cached_tokens: 3,
    });
    record.pid = Some(12345);

    let json = serde_json::to_string(&record).unwrap();
    let deserialized: SessionRecord = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized.id, "rt-1");
    assert_eq!(deserialized.engine, "codex");
    assert_eq!(deserialized.total_usage.input_tokens, 42);
    assert_eq!(deserialized.pid, Some(12345));
}
