//! Subprocess-based [`Engine`] driver with streaming JSONL normalization.

use std::future::Future;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{ChildStderr, Command};
use tokio_stream::wrappers::ReceiverStream;

use crate::driver::process::terminate_child;
use crate::engine::{Engine, EngineKind, Permission, RunConfig, RunHandle};
use crate::error::{Error, Result};
use crate::event::{AcpEvent, ErrorCode, Timestamp};
use crate::normalizer::{AnyNormalizer, Normalizer};

/// Bounded event channel capacity between the subprocess reader task and stream consumer.
const EVENT_CHANNEL_CAPACITY: usize = 1024;
/// Maximum stderr bytes retained in memory for diagnostics (excess bytes are drained and discarded).
const MAX_STDERR_BYTES: usize = 64 * 1024;
/// Bounded wait for draining remaining stderr after a child exits.
const STDERR_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);
/// Timeout applied to `<engine> --version` health checks.
const HEALTH_CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// Executes an AI CLI as an isolated child process and normalizes its stdout.
#[derive(Debug, Clone)]
pub struct RawCliDriver {
    kind: EngineKind,
}

impl RawCliDriver {
    /// Creates a driver targeting `kind`.
    #[must_use]
    pub fn new(kind: EngineKind) -> Self {
        Self { kind }
    }

    fn build_command(&self, prompt: &str, config: &RunConfig) -> Command {
        match &self.kind {
            EngineKind::Codex => {
                let mut cmd = Command::new("codex");
                cmd.args(["exec", "--json"]);
                match config.permission {
                    Permission::ApproveAll => {
                        cmd.arg("--dangerously-bypass-approvals-and-sandbox");
                    }
                    Permission::DenyAll => {
                        cmd.args(["-s", "read-only"]);
                    }
                    Permission::ApproveReads => {}
                }
                if let Some(model) = &config.model {
                    cmd.args(["-m", model]);
                }
                cmd.arg("-C").arg(&config.cwd);
                cmd.arg(prompt);
                cmd
            }
            EngineKind::Gemini => {
                let mut cmd = Command::new("gemini");
                cmd.args(["-p", prompt, "-o", "stream-json", "-y"]);
                if let Some(model) = &config.model {
                    cmd.args(["-m", model]);
                }
                cmd
            }
            EngineKind::Claude => {
                let mut cmd = Command::new("claude");
                cmd.args(["-p", prompt, "--output-format", "stream-json"]);
                if let Some(model) = &config.model {
                    cmd.args(["--model", model]);
                }
                cmd
            }
            EngineKind::Custom(name) => {
                let mut cmd = Command::new(name);
                cmd.args(["-p", prompt]);
                if let Some(model) = &config.model {
                    cmd.args(["-m", model]);
                }
                cmd
            }
        }
    }
    fn spawn_run(&self, prompt: &str, config: &RunConfig) -> Result<RunHandle> {
        let mut cmd = self.build_command(prompt, config);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        cmd.current_dir(&config.cwd);
        cmd.env("ACP_LITE", "1");
        #[cfg(unix)]
        cmd.process_group(0);

        let mut child = cmd.spawn().map_err(|source| Error::SpawnFailed {
            command: self.kind.to_string(),
            source,
        })?;
        let child_pid = child.id();

        let stdout = child
            .stdout
            .take()
            .ok_or(Error::PipeUnavailable { stream: "stdout" })?;
        let stderr = child
            .stderr
            .take()
            .ok_or(Error::PipeUnavailable { stream: "stderr" })?;

        let (tx, rx) = tokio::sync::mpsc::channel::<AcpEvent>(EVENT_CHANNEL_CAPACITY);
        let normalizer = AnyNormalizer::for_kind(&self.kind);
        let timeout = config.timeout;

        tokio::spawn(async move {
            let stderr_handle = tokio::spawn(drain_bounded_stderr(stderr));
            let deadline = tokio::time::Instant::now() + timeout;

            let outcome = tokio::time::timeout_at(deadline, async {
                let mut lines = BufReader::new(stdout).lines();
                let mut saw_completed = false;

                while let Ok(Some(line)) = lines.next_line().await {
                    let Some(event) = normalizer.normalize(&line) else {
                        continue;
                    };
                    if event.is_terminal() {
                        saw_completed = true;
                    }
                    if tx.send(event).await.is_err() {
                        return StreamOutcome::ReceiverDropped;
                    }
                }

                StreamOutcome::Finished {
                    exit_status: child.wait().await,
                    saw_completed,
                }
            })
            .await;

            match outcome {
                Err(_) => {
                    terminate_child(&mut child).await;
                    stderr_handle.abort();
                    let _ = tx
                        .send(AcpEvent::Error {
                            code: ErrorCode::Timeout,
                            message: format_timeout_message(timeout),
                            ts: Timestamp::now(),
                        })
                        .await;
                }
                Ok(StreamOutcome::ReceiverDropped) => {
                    terminate_child(&mut child).await;
                    stderr_handle.abort();
                }
                Ok(StreamOutcome::Finished {
                    exit_status: Ok(status),
                    saw_completed,
                }) => {
                    if !status.success() && !saw_completed {
                        let stderr_text = tokio::time::timeout(STDERR_DRAIN_TIMEOUT, stderr_handle)
                            .await
                            .ok()
                            .and_then(std::result::Result::ok)
                            .unwrap_or_default();
                        let trimmed = stderr_text.trim();
                        let message = if trimmed.is_empty() {
                            format!("process exited with {status}")
                        } else {
                            format!("process exited with {status}: {trimmed}")
                        };
                        let _ = tx
                            .send(AcpEvent::Error {
                                code: ErrorCode::ProcessExit,
                                message,
                                ts: Timestamp::now(),
                            })
                            .await;
                    } else {
                        stderr_handle.abort();
                    }
                }
                Ok(StreamOutcome::Finished {
                    exit_status: Err(_),
                    ..
                }) => {
                    stderr_handle.abort();
                }
            }
        });

        Ok(RunHandle::new(child_pid, Box::pin(ReceiverStream::new(rx))))
    }
}

enum StreamOutcome {
    Finished {
        exit_status: std::io::Result<ExitStatus>,
        saw_completed: bool,
    },
    ReceiverDropped,
}

impl Engine for RawCliDriver {
    fn run<'a>(
        &'a self,
        prompt: &'a str,
        config: &'a RunConfig,
    ) -> impl Future<Output = Result<RunHandle>> + Send + 'a {
        std::future::ready(self.spawn_run(prompt, config))
    }

    async fn health(&self) -> Result<String> {
        let command = self.kind.as_str();
        let output = tokio::time::timeout(
            HEALTH_CHECK_TIMEOUT,
            Command::new(command).arg("--version").output(),
        )
        .await
        .map_err(|_| Error::HealthCheckFailed {
            command: command.to_owned(),
            reason: format!("timed out after {}s", HEALTH_CHECK_TIMEOUT.as_secs()),
        })?
        .map_err(|source| Error::SpawnFailed {
            command: command.to_owned(),
            source,
        })?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        } else {
            Err(Error::HealthCheckFailed {
                command: command.to_owned(),
                reason: "not found or failed".to_owned(),
            })
        }
    }

    fn engine_kind(&self) -> &EngineKind {
        &self.kind
    }
}

async fn drain_bounded_stderr(mut stderr: ChildStderr) -> String {
    let mut captured = Vec::new();
    let mut truncated = false;
    let mut chunk = [0u8; 4096];

    while let Ok(n) = stderr.read(&mut chunk).await {
        if n == 0 {
            break;
        }
        let remaining = MAX_STDERR_BYTES.saturating_sub(captured.len());
        if remaining > 0 {
            let take = remaining.min(n);
            captured.extend_from_slice(&chunk[..take]);
            if take < n {
                truncated = true;
            }
        } else {
            truncated = true;
        }
    }

    let mut text = String::from_utf8_lossy(&captured).into_owned();
    if truncated {
        text.push_str("\n...[stderr truncated]");
    }
    text
}

fn format_timeout_message(timeout: Duration) -> String {
    if timeout.subsec_nanos() == 0 {
        format!("process timed out after {}s", timeout.as_secs())
    } else {
        format!("process timed out after {}ms", timeout.as_millis())
    }
}
