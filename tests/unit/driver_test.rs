#[cfg(unix)]
mod unix_process_group_tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Stdio;
    use std::sync::LazyLock;
    use std::time::Duration;

    use acp_lite::driver::raw_cli::RawCliDriver;
    use acp_lite::engine::{Engine, EngineKind, RunConfig};
    use acp_lite::error::Error;
    use acp_lite::event::{AcpEvent, ErrorCode};
    use tokio::sync::Mutex;
    use tokio_stream::StreamExt;

    // Serialize subprocess-spawning tests within the same test binary so
    // `fs::write` of helper scripts never races with concurrent `fork()`/`exec()`.
    static SUBPROCESS_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

    fn write_helper_script(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path
    }

    /// Returns true while the process exists and is not a zombie.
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
        let _guard = SUBPROCESS_LOCK.lock().await;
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

        let driver =
            RawCliDriver::new(EngineKind::custom(script.to_string_lossy().into_owned()).unwrap());
        let config = RunConfig::new(dir.path()).with_timeout(Duration::from_secs(15));

        let handle = driver.run("ignored", &config).await.unwrap();
        let child_pid = handle.pid.expect("child should report a PID");
        let mut stream = handle.events;

        let first = tokio::time::timeout(Duration::from_secs(5), stream.next())
            .await
            .expect("timed out waiting for helper output")
            .expect("stream ended before helper output");

        let line = match first {
            AcpEvent::TextDelta { text, .. } => text,
            other => panic!("expected TextDelta, got {other:?}"),
        };

        let reported_pid = parse_field(&line, "PID=");
        let process_group_id = parse_field(&line, "PGID=");
        let grandchild_pid = parse_field(&line, "GRANDCHILD=");

        assert_eq!(reported_pid, child_pid);
        assert_eq!(
            process_group_id, child_pid,
            "child should be leader of its own process group (process_group(0))"
        );

        let status = tokio::process::Command::new("kill")
            .args(["-TERM", "--", &format!("-{child_pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .unwrap();
        assert!(status.success(), "kill -TERM -{child_pid} should succeed");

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
        let _guard = SUBPROCESS_LOCK.lock().await;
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

        let driver =
            RawCliDriver::new(EngineKind::custom(script.to_string_lossy().into_owned()).unwrap());
        let config = RunConfig::new(dir.path()).with_timeout(Duration::from_millis(1500));

        let mut handle = driver.run("ignored", &config).await.unwrap();

        let mut grandchild_pid = None;
        let mut saw_timeout = false;

        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(event) = handle.events.next().await {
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

    #[tokio::test]
    async fn dropping_stream_terminates_child_process_group() {
        let _guard = SUBPROCESS_LOCK.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let script = write_helper_script(
            dir.path(),
            "drop_tree.sh",
            "#!/bin/sh\n\
             sleep 30 &\n\
             GRANDCHILD=$!\n\
             echo \"GRANDCHILD=$GRANDCHILD\"\n\
             while true; do echo tick; sleep 0.05; done\n",
        );

        let driver =
            RawCliDriver::new(EngineKind::custom(script.to_string_lossy().into_owned()).unwrap());
        let config = RunConfig::new(dir.path()).with_timeout(Duration::from_secs(15));

        let mut handle = driver.run("ignored", &config).await.unwrap();
        let first = tokio::time::timeout(Duration::from_secs(5), handle.events.next())
            .await
            .unwrap()
            .unwrap();
        let grandchild_pid = match first {
            AcpEvent::TextDelta { text, .. } => parse_field(&text, "GRANDCHILD="),
            other => panic!("expected TextDelta, got {other:?}"),
        };

        // Drop the stream early while the child continues emitting lines.
        drop(handle);

        let grandchild_exited = wait_for_exit(grandchild_pid, Duration::from_secs(3)).await;
        if !grandchild_exited {
            let _ = tokio::process::Command::new("kill")
                .args(["-KILL", &grandchild_pid.to_string()])
                .status()
                .await;
            panic!("grandchild process {grandchild_pid} survived stream drop");
        }
    }

    #[tokio::test]
    async fn non_zero_exit_emits_bounded_stderr_error() {
        let _guard = SUBPROCESS_LOCK.lock().await;
        let dir = tempfile::tempdir().unwrap();
        // Write > 80 KiB to stderr and exit non-zero to verify bounded capture without pipe deadlock.
        let script = write_helper_script(
            dir.path(),
            "huge_stderr.sh",
            "#!/bin/sh\n\
             head -c 81920 /dev/zero | tr '\\0' 'E' >&2\n\
             exit 7\n",
        );

        let driver =
            RawCliDriver::new(EngineKind::custom(script.to_string_lossy().into_owned()).unwrap());
        let config = RunConfig::new(dir.path()).with_timeout(Duration::from_secs(10));

        let mut handle = driver.run("ignored", &config).await.unwrap();
        let mut error_msg = None;
        while let Some(event) = handle.events.next().await {
            if let AcpEvent::Error {
                code: ErrorCode::ProcessExit,
                message,
                ..
            } = event
            {
                error_msg = Some(message);
            }
        }

        let msg = error_msg.expect("expected ProcessExit error event");
        assert!(
            msg.contains("...[stderr truncated]"),
            "stderr should be truncated"
        );
        assert!(msg.len() < 70 * 1024, "stderr buffer must stay bounded");
    }

    #[tokio::test]
    async fn health_check_succeeds_and_fails_with_typed_errors() {
        let dir = tempfile::tempdir().unwrap();
        let ok_script = write_helper_script(
            dir.path(),
            "ok_health.sh",
            "#!/bin/sh\necho 'custom-cli 1.2.3'\n",
        );
        let ok_driver = RawCliDriver::new(
            EngineKind::custom(ok_script.to_string_lossy().into_owned()).unwrap(),
        );
        assert_eq!(ok_driver.health().await.unwrap(), "custom-cli 1.2.3");

        let fail_script = write_helper_script(dir.path(), "fail_health.sh", "#!/bin/sh\nexit 1\n");
        let fail_driver = RawCliDriver::new(
            EngineKind::custom(fail_script.to_string_lossy().into_owned()).unwrap(),
        );
        assert!(matches!(
            fail_driver.health().await,
            Err(Error::HealthCheckFailed { .. })
        ));

        let missing_driver =
            RawCliDriver::new(EngineKind::custom("/nonexistent/acp-lite-missing-bin").unwrap());
        assert!(matches!(
            missing_driver.health().await,
            Err(Error::SpawnFailed { .. })
        ));
    }
}
