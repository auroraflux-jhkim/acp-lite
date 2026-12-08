use std::path::PathBuf;
use std::time::Duration;

use acp_lite::engine::{EngineKind, Permission};
use acp_lite::error::Error;
use acp_lite::event::{AcpEvent, Timestamp, TokenUsage};
use acp_lite::session::{EventWriter, SessionId, SessionRecord, SessionRepository, SessionState};

fn sid(raw: &str) -> SessionId {
    SessionId::new(raw).unwrap()
}

#[test]
fn session_id_validation() {
    assert!(SessionId::new("abc-123_XYZ").is_ok());
    assert_ne!(SessionId::generate().as_str(), "");

    for invalid in ["", " ", "../escape", "a/b", "a\\b", "foo.bar", "a\0b"] {
        assert!(
            matches!(SessionId::new(invalid), Err(Error::InvalidSessionId(_))),
            "expected InvalidSessionId for {invalid:?}"
        );
        let json = serde_json::to_string(invalid).unwrap();
        assert!(
            serde_json::from_str::<SessionId>(&json).is_err(),
            "expected deserialize failure for {invalid:?}"
        );
    }
}

#[test]
fn domain_enum_roundtrips() {
    for raw in ["codex", "gemini", "claude", "my-custom-cli"] {
        let parsed: EngineKind = raw.parse().unwrap();
        assert_eq!(parsed.as_str(), raw);
        let json = serde_json::to_string(&parsed).unwrap();
        assert_eq!(json, format!("\"{raw}\""));
        let decoded: EngineKind = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, parsed);
    }
    assert!(matches!(
        "   ".parse::<EngineKind>(),
        Err(Error::InvalidEngineName)
    ));

    for (raw, expected) in [
        ("approve-reads", Permission::ApproveReads),
        ("approve-all", Permission::ApproveAll),
        ("deny-all", Permission::DenyAll),
    ] {
        assert_eq!(raw.parse::<Permission>().unwrap(), expected);
        assert_eq!(expected.to_string(), raw);
    }
    assert!(matches!(
        "yolo".parse::<Permission>(),
        Err(Error::InvalidPermission(_))
    ));

    for (raw, expected) in [
        ("running", SessionState::Running),
        ("completed", SessionState::Completed),
        ("failed", SessionState::Failed),
        ("cancelled", SessionState::Cancelled),
    ] {
        assert_eq!(raw.parse::<SessionState>().unwrap(), expected);
        assert_eq!(expected.to_string(), raw);
    }
    assert!(matches!(
        "paused".parse::<SessionState>(),
        Err(Error::InvalidSessionState(_))
    ));
}

#[test]
fn session_record_new_is_running() {
    let r = SessionRecord::new(sid("s1"), EngineKind::Gemini, "/tmp");
    assert!(r.is_running());
    assert_eq!(r.state, SessionState::Running);
    assert_eq!(r.turn_count, 1);
}

#[test]
fn session_record_state_transitions() {
    let mut r = SessionRecord::new(sid("s1"), EngineKind::Codex, "/tmp");

    r.complete();
    assert_eq!(r.state, SessionState::Completed);
    assert!(!r.is_running());

    let mut r2 = SessionRecord::new(sid("s2"), EngineKind::Gemini, "/tmp");
    r2.fail("timeout");
    assert_eq!(r2.state, SessionState::Failed);
    assert_eq!(r2.error.as_deref(), Some("timeout"));

    let mut r3 = SessionRecord::new(sid("s3"), EngineKind::Codex, "/tmp");
    r3.cancel();
    assert_eq!(r3.state, SessionState::Cancelled);
}

#[test]
fn session_record_add_usage() {
    let mut r = SessionRecord::new(sid("s1"), EngineKind::Codex, "/tmp");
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
    let id = sid("test-1");

    // Create
    let record = SessionRecord::new(id.clone(), EngineKind::Gemini, "/tmp");
    repo.save(&record).unwrap();
    assert!(repo.exists(&id));

    // Read
    let loaded = repo.load(&id).unwrap();
    assert_eq!(loaded.id, "test-1");
    assert_eq!(loaded.engine, EngineKind::Gemini);

    // List
    let all = repo.list(None, None).unwrap();
    assert_eq!(all.len(), 1);

    // Filter by engine
    let codex = repo.list(Some(&EngineKind::Codex), None).unwrap();
    assert_eq!(codex.len(), 0);

    // Delete
    repo.delete(&id).unwrap();
    assert!(!repo.exists(&id));
}

#[test]
fn repository_list_filter_state() {
    let dir = tempfile::tempdir().unwrap();
    let repo = SessionRepository::from_path(dir.path().to_path_buf()).unwrap();

    let r1 = SessionRecord::new(sid("s1"), EngineKind::Codex, "/tmp");
    repo.save(&r1).unwrap();

    let mut r2 = SessionRecord::new(sid("s2"), EngineKind::Codex, "/tmp");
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
    let id = sid("atomic-test");

    let record = SessionRecord::new(id.clone(), EngineKind::Gemini, "/tmp");
    repo.save(&record).unwrap();

    // Verify no .tmp file remains
    let tmp_path = dir.path().join("atomic-test.json.tmp");
    assert!(!tmp_path.exists());

    // Verify json file exists and is valid
    let loaded = repo.load(&id).unwrap();
    assert_eq!(loaded.id, "atomic-test");
}

#[test]
fn repository_not_found_and_corrupted_json_errors_are_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let repo = SessionRepository::from_path(dir.path().to_path_buf()).unwrap();

    let err = repo.load(&sid("nonexistent")).unwrap_err();
    assert!(matches!(err, Error::SessionNotFound(_)));

    let corrupt_id = sid("corrupt-1");
    std::fs::write(dir.path().join("corrupt-1.json"), "{not valid json").unwrap();
    let err = repo.load(&corrupt_id).unwrap_err();
    assert!(matches!(err, Error::Json(_)));
}

#[test]
fn repository_cleanup_removes_only_expired_non_running_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let repo = SessionRepository::from_path(dir.path().to_path_buf()).unwrap();

    let old_ts = Timestamp::from_second(1_000_000).unwrap();

    let mut expired_done = SessionRecord::new(sid("old-done"), EngineKind::Codex, "/tmp");
    expired_done.complete();
    expired_done.last_turn_at = old_ts;
    repo.save(&expired_done).unwrap();

    let mut expired_running = SessionRecord::new(sid("old-running"), EngineKind::Codex, "/tmp");
    expired_running.last_turn_at = old_ts;
    repo.save(&expired_running).unwrap();

    let mut fresh_done = SessionRecord::new(sid("fresh-done"), EngineKind::Codex, "/tmp");
    fresh_done.complete();
    repo.save(&fresh_done).unwrap();

    let cleaned = repo.cleanup(Duration::from_secs(3600)).unwrap();
    assert_eq!(cleaned, 1);
    assert!(!repo.exists(&sid("old-done")));
    assert!(repo.exists(&sid("old-running")));
    assert!(repo.exists(&sid("fresh-done")));
}

#[test]
fn event_writer_lazy_append_and_raw_line() {
    let dir = tempfile::tempdir().unwrap();
    let id = sid("ew-test");
    let mut writer = EventWriter::new(dir.path(), &id);
    assert!(!writer.path().exists(), "file should be created lazily");

    let event = AcpEvent::Status {
        text: "hello".to_owned(),
        ts: Timestamp::now(),
    };
    writer.append(&event).unwrap();
    writer.append(&event).unwrap();
    writer
        .append_raw_line(br#"{"type":"status","text":"raw","ts":"2026-03-11T00:00:00Z"}"#)
        .unwrap();

    let content = std::fs::read_to_string(writer.path()).unwrap();
    let lines: Vec<&str> = content.lines().collect();
    assert_eq!(lines.len(), 3);

    for line in &lines {
        let _: serde_json::Value = serde_json::from_str(line).unwrap();
    }
}

#[test]
fn session_record_serialization_roundtrip() {
    let mut record = SessionRecord::new(sid("rt-1"), EngineKind::Codex, PathBuf::from("/tmp/test"));
    record.add_usage(&TokenUsage {
        input_tokens: 42,
        output_tokens: 7,
        cached_tokens: 3,
    });
    record.pid = Some(12345);

    let json = serde_json::to_string(&record).unwrap();
    let deserialized: SessionRecord = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized.id, "rt-1");
    assert_eq!(deserialized.engine, EngineKind::Codex);
    assert_eq!(deserialized.cwd, PathBuf::from("/tmp/test"));
    assert_eq!(deserialized.total_usage.input_tokens, 42);
    assert_eq!(deserialized.pid, Some(12345));
}
