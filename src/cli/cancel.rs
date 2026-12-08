use crate::session::repository::SessionRepository;
use anyhow::Result;

#[derive(Debug, clap::Args)]
pub struct CancelArgs {
    /// Session ID to cancel
    pub session_id: String,
}

pub async fn execute(args: CancelArgs) -> Result<i32> {
    let repo = SessionRepository::new()?;

    let mut record = match repo.load(&args.session_id) {
        Ok(r) => r,
        Err(_) => {
            eprintln!("Session not found: {}", args.session_id);
            return Ok(4);
        }
    };

    if !record.is_running() {
        eprintln!(
            "Session {} is not running ({:?})",
            args.session_id, record.state
        );
        return Ok(0);
    }

    // Kill process if pid is known
    if let Some(pid) = record.pid {
        #[cfg(unix)]
        {
            use std::process::Stdio;
            use tokio::process::Command;
            // SIGTERM to the child's process group (spawned with process_group(0))
            let status = Command::new("kill")
                .args(["-TERM", "--", &format!("-{pid}")])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
            if status.is_ok_and(|s| s.success()) {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                // Force kill if still alive
                let _ = Command::new("kill")
                    .args(["-KILL", "--", &format!("-{pid}")])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await;
            }
        }
        #[cfg(not(unix))]
        {
            let _ = pid;
        }
    }

    record.cancel();
    repo.save(&record)?;

    let result = serde_json::json!({
        "session_id": args.session_id,
        "state": "cancelled",
    });
    println!("{}", serde_json::to_string(&result)?);

    Ok(0)
}
