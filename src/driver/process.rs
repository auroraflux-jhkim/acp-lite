//! Shared cross-platform child and process-group termination helpers.

#[cfg(unix)]
use std::process::Stdio;
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use tokio::process::Command;

#[cfg(unix)]
const GRACEFUL_SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(500);
#[cfg(unix)]
const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Terminates a spawned child and (on Unix) its entire process group.
///
/// Children spawned by [`RawCliDriver`](super::raw_cli::RawCliDriver) are placed
/// in their own process group via `process_group(0)`, so signaling `-<pid>`
/// terminates descendant processes as well.
pub(crate) async fn terminate_child(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id()
        && signal_process_group(pid, "-TERM").await
    {
        if tokio::time::timeout(GRACEFUL_SHUTDOWN_TIMEOUT, child.wait())
            .await
            .is_ok()
        {
            return;
        }
        let _ = signal_process_group(pid, "-KILL").await;
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

/// Terminates an external process group identified by leader `pid`.
///
/// Sends `SIGTERM`, polls briefly until the group exits (up to 500 ms), and
/// escalates to `SIGKILL` if any process in the group remains alive.
pub(crate) async fn terminate_process_group(pid: u32) {
    #[cfg(unix)]
    {
        if !signal_process_group(pid, "-TERM").await {
            return;
        }
        let deadline = tokio::time::Instant::now() + GRACEFUL_SHUTDOWN_TIMEOUT;
        while tokio::time::Instant::now() < deadline {
            tokio::time::sleep(POLL_INTERVAL).await;
            if !process_group_exists(pid).await {
                return;
            }
        }
        let _ = signal_process_group(pid, "-KILL").await;
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

#[cfg(unix)]
async fn signal_process_group(pid: u32, signal: &str) -> bool {
    Command::new("kill")
        .args([signal, "--", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .is_ok_and(|status| status.success())
}

#[cfg(unix)]
async fn process_group_exists(pid: u32) -> bool {
    signal_process_group(pid, "-0").await
}
