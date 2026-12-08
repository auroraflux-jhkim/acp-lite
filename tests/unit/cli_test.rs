use std::process::Command;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_acp-lite")
}

#[cfg(unix)]
fn write_script(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    let mut perms = std::fs::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&path, perms).unwrap();
    path
}

#[test]
fn cli_missing_cwd_exits_with_code_4() {
    let data_dir = tempfile::tempdir().unwrap();
    let out = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args([
            "run",
            "codex",
            "hello",
            "--cwd",
            "/nonexistent/acp-lite-dir-xyz",
        ])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(4));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["type"], "error");
    assert_eq!(json["code"], "MISSING_CWD");
}

#[test]
fn cli_invalid_permission_and_status_exit_with_code_2() {
    let data_dir = tempfile::tempdir().unwrap();

    let out = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args(["run", "codex", "hello", "--permission", "bogus"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown permission mode"));

    let out = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args(["list", "--status", "bogus"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown status filter"));
}

#[test]
fn cli_missing_and_traversal_session_ids_exit_with_code_4() {
    let data_dir = tempfile::tempdir().unwrap();

    for id in ["does-not-exist", "../escape"] {
        let status_out = Command::new(bin())
            .env("XDG_DATA_HOME", data_dir.path())
            .args(["status", id])
            .output()
            .unwrap();
        assert_eq!(status_out.status.code(), Some(4));

        let cancel_out = Command::new(bin())
            .env("XDG_DATA_HOME", data_dir.path())
            .args(["cancel", id])
            .output()
            .unwrap();
        assert_eq!(cancel_out.status.code(), Some(4));
    }
}

#[cfg(unix)]
#[test]
fn cli_run_status_list_stream_and_health_end_to_end() {
    let work_dir = tempfile::tempdir().unwrap();
    let data_dir = tempfile::tempdir().unwrap();
    let script = write_script(
        work_dir.path(),
        "echo_agent.sh",
        "#!/bin/sh\n\
         if [ \"$1\" = \"--version\" ]; then echo 'echo-agent 0.1.0'; exit 0; fi\n\
         echo \"env=$ACP_LITE\"\n\
         echo \"line2\"\n",
    );
    let engine = script.to_string_lossy().into_owned();

    // 1. Health check
    let health = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args(["health", &engine])
        .output()
        .unwrap();
    assert_eq!(health.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&health.stdout).contains("echo-agent 0.1.0"));

    // 2. Run in JSON mode
    let run = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args([
            "run",
            &engine,
            "hi",
            "--cwd",
            work_dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(0));
    let summary: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    let session_id = summary["session_id"].as_str().unwrap();
    assert_eq!(summary["state"], "completed");
    assert_eq!(summary["text"], "env=1\nline2\n");

    // 3. Status for single session (json and text)
    let status = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args(["status", session_id])
        .output()
        .unwrap();
    assert_eq!(status.status.code(), Some(0));
    let record: serde_json::Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(record["id"], session_id);
    assert_eq!(record["state"], "completed");

    let status_text = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args(["status", session_id, "--format", "text"])
        .output()
        .unwrap();
    assert_eq!(status_text.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&status_text.stdout).contains(session_id));

    // 4. List filtered by status
    let list = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args(["list", "--status", "completed"])
        .output()
        .unwrap();
    assert_eq!(list.status.code(), Some(0));
    let items: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(items.as_array().unwrap().len(), 1);

    // 5. Run in --stream mode
    let stream = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args([
            "run",
            &engine,
            "hi",
            "--cwd",
            work_dir.path().to_str().unwrap(),
            "--stream",
        ])
        .output()
        .unwrap();
    assert_eq!(stream.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&stream.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    for line in lines {
        let ev: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(ev["type"], "text_delta");
    }

    // 6. Run in --format text mode
    let text_run = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args([
            "run",
            &engine,
            "hi",
            "--cwd",
            work_dir.path().to_str().unwrap(),
            "--format",
            "text",
        ])
        .output()
        .unwrap();
    assert_eq!(text_run.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&text_run.stdout), "env=1\nline2\n");
}

#[cfg(unix)]
#[test]
fn cli_cancel_running_session_preserves_cancelled_state() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let work_dir = tempfile::tempdir().unwrap();
    let data_dir = tempfile::tempdir().unwrap();
    let script = write_script(
        work_dir.path(),
        "slow_agent.sh",
        "#!/bin/sh\necho ready\nsleep 30\n",
    );
    let engine = script.to_string_lossy().into_owned();

    let mut child = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args([
            "run",
            &engine,
            "wait",
            "--cwd",
            work_dir.path().to_str().unwrap(),
            "--stream",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    // Wait for first streamed line so we know the child process & session file are live.
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut first_line = String::new();
    reader.read_line(&mut first_line).unwrap();
    assert!(first_line.contains("ready"));

    // Find the running session via `list --status running`.
    let deadline = Instant::now() + Duration::from_secs(3);
    let session_id = loop {
        let list = Command::new(bin())
            .env("XDG_DATA_HOME", data_dir.path())
            .args(["list", "--status", "running"])
            .output()
            .unwrap();
        let items: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
        if let Some(id) = items
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|r| r["id"].as_str())
        {
            break id.to_owned();
        }
        assert!(Instant::now() < deadline, "running session never appeared");
        std::thread::sleep(Duration::from_millis(25));
    };

    let cancel = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args(["cancel", &session_id])
        .output()
        .unwrap();
    assert_eq!(cancel.status.code(), Some(0));
    let cancel_json: serde_json::Value = serde_json::from_slice(&cancel.stdout).unwrap();
    assert_eq!(cancel_json["session_id"], session_id);
    assert_eq!(cancel_json["state"], "cancelled");

    let _ = child.wait().unwrap();

    let status = Command::new(bin())
        .env("XDG_DATA_HOME", data_dir.path())
        .args(["status", &session_id])
        .output()
        .unwrap();
    let record: serde_json::Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(record["state"], "cancelled");
}
