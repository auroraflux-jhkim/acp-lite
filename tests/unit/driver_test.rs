#[cfg(unix)]
mod unix_process_group_tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Stdio;
    use std::sync::OnceLock;
    use std::time::Duration;

    use acp_lite::driver::raw_cli::RawCliDriver;
    use acp_lite::engine::{Engine, EngineKind, RunConfig};
    use acp_lite::event::{AcpEvent, ErrorCode};
    use tokio::sync::Mutex;
    use tokio_stream::StreamExt;

    fn subprocess_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    fn write_helper_script(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path
    }

    /// Returns true while the process exists and is not a zombie.
    /// On Linux an orphaned, already-killed process can linger as a zombie
    /// until it is reaped, and `kill -0` still succeeds for zombies.
    async fn process_alive(pid: u32) -> bool {
        let output = tokio::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .stderr(Stdio::null())
            .output()
            .await;
        match output {
            Ok(out) => {
                let stat = String::from_utf8_lossy(&out.stdout);
                let stat = stat.trim();
                !stat.is_empty() && !stat.starts_with('Z')
            }
            Err(_) => false,
        }
    }

    async fn wait_for_exit(pid: u32, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        while tokio::time::Instant::now() < deadline {
            if !process_alive(pid).await {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        !process_alive(pid).await
    }

    fn parse_field(line: &str, key: &str) -> u32 {
        line.split_whitespace()
            .find_map(|tok| tok.strip_prefix(key))
            .unwrap_or_else(|| panic!("missing {key} in line: {line:?}"))
            .parse()
            .unwrap()
    }

    #[tokio::test]
    async fn child_starts_in_own_process_group_and_group_signal_kills_tree() {
        let _guard = subprocess_lock().lock().await;
        let dir = tempfile::tempdir().unwrap();
        let script = write_helper_script(
            dir.path(),
            "spawn_tree.sh",
            "#!/bin/sh\n\
             sleep 30 &\n\
             GRANDCHILD=$!\n\
             PGID=$(ps -o pgid= -p $$ | tr -d ' ')\n\
             echo \"PID=$$ PGID=$PGID GRANDCHILD=$GRANDCHILD\"\n\
             wait \"$GRANDCHILD\"\n",
        );

        let driver = RawCliDriver::new(EngineKind::Custom(script.to_string_lossy().into_owned()));
        let config = RunConfig {
            cwd: dir.path().to_path_buf(),
            timeout_secs: 15,
            ..Default::default()
        };

        let (child_pid, mut stream) = driver.run("ignored", &config).await.unwrap();
        let child_pid = child_pid.expect("child should report a PID");

        let first = tokio::time::timeout(Duration::from_secs(5), stream.next())
            .await
            .expect("timed out waiting for helper output")
            .expect("stream ended before helper output");

        let line = match first {
            AcpEvent::TextDelta { text, .. } => text,
            other => panic!("expected TextDelta, got {other:?}"),
        };

        let reported_pid = parse_field(&line, "PID=");
        let reported_pgid = parse_field(&line, "PGID=");
        let grandchild_pid = parse_field(&line, "GRANDCHILD=");

        assert_eq!(reported_pid, child_pid);
        assert_eq!(
            reported_pgid, child_pid,
            "child should be leader of its own process group (process_group(0))"
        );

        // Signal the child's process group the same way `acp-lite cancel` does.
        let status = tokio::process::Command::new("kill")
            .args(["-TERM", "--", &format!("-{child_pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .unwrap();
        assert!(status.success(), "kill -TERM -{child_pid} should succeed");

        // Drain the stream so the child is reaped.
        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            while stream.next().await.is_some() {}
        })
        .await;

        let grandchild_exited = wait_for_exit(grandchild_pid, Duration::from_secs(3)).await;
        if !grandchild_exited {
            let _ = tokio::process::Command::new("kill")
                .args(["-KILL", &grandchild_pid.to_string()])
                .status()
                .await;
            panic!("grandchild process {grandchild_pid} survived process-group SIGTERM");
        }
    }

    #[tokio::test]
    async fn timeout_terminates_child_process_group() {
        let _guard = subprocess_lock().lock().await;
        let dir = tempfile::tempdir().unwrap();
        let script = write_helper_script(
            dir.path(),
            "timeout_tree.sh",
            "#!/bin/sh\n\
             sleep 30 &\n\
             GRANDCHILD=$!\n\
             echo \"GRANDCHILD=$GRANDCHILD\"\n\
             wait \"$GRANDCHILD\"\n",
        );

        let driver = RawCliDriver::new(EngineKind::Custom(script.to_string_lossy().into_owned()));
        let config = RunConfig {
            cwd: dir.path().to_path_buf(),
            timeout_secs: 1,
            ..Default::default()
        };

        let (_child_pid, mut stream) = driver.run("ignored", &config).await.unwrap();

        let mut grandchild_pid = None;
        let mut saw_timeout = false;

        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(event) = stream.next().await {
                match event {
                    AcpEvent::TextDelta { text, .. } if text.contains("GRANDCHILD=") => {
                        grandchild_pid = Some(parse_field(&text, "GRANDCHILD="));
                    }
                    AcpEvent::Error {
                        code: ErrorCode::Timeout,
                        ..
                    } => {
                        saw_timeout = true;
                    }
                    _ => {}
                }
            }
        })
        .await;

        assert!(saw_timeout, "expected Timeout error event");
        let grandchild_pid = grandchild_pid.expect("expected grandchild PID from helper");

        let grandchild_exited = wait_for_exit(grandchild_pid, Duration::from_secs(3)).await;
        if !grandchild_exited {
            let _ = tokio::process::Command::new("kill")
                .args(["-KILL", &grandchild_pid.to_string()])
                .status()
                .await;
            panic!("grandchild process {grandchild_pid} survived timeout termination");
        }
    }
}
