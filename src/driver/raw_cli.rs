use anyhow::Result;
use chrono::Utc;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio_stream::wrappers::ReceiverStream;

use crate::engine::{Engine, EngineKind, EventStream, Permission, RunConfig};
use crate::event::{AcpEvent, ErrorCode};
use crate::normalizer::{
    Normalizer, claude::ClaudeNormalizer, codex::CodexNormalizer, gemini::GeminiNormalizer,
};

pub struct RawCliDriver {
    kind: EngineKind,
}

impl RawCliDriver {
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
                cmd.args(["-C", &config.cwd.to_string_lossy()]);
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

    fn get_normalizer(&self) -> Box<dyn Normalizer> {
        match &self.kind {
            EngineKind::Codex => Box::new(CodexNormalizer),
            EngineKind::Gemini => Box::new(GeminiNormalizer),
            EngineKind::Claude => Box::new(ClaudeNormalizer),
            EngineKind::Custom(_) => Box::new(crate::normalizer::PassthroughNormalizer),
        }
    }

    fn command_name(&self) -> &str {
        match &self.kind {
            EngineKind::Codex => "codex",
            EngineKind::Gemini => "gemini",
            EngineKind::Claude => "claude",
            EngineKind::Custom(name) => name,
        }
    }
}

impl Engine for RawCliDriver {
    async fn run<'a>(
        &'a self,
        prompt: &'a str,
        config: &'a RunConfig,
    ) -> Result<(Option<u32>, EventStream)> {
        let mut cmd = self.build_command(prompt, config);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        cmd.current_dir(&config.cwd);
        cmd.env("ACP_LITE", "1");
        #[cfg(unix)]
        cmd.process_group(0);

        let mut child = cmd.spawn()?;
        let child_pid = child.id();

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("failed to capture stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow::anyhow!("failed to capture stderr"))?;

        let (tx, rx) = tokio::sync::mpsc::channel::<AcpEvent>(1024);
        let normalizer = self.get_normalizer();
        let timeout_secs = config.timeout_secs;

        tokio::spawn(async move {
            // Collect stderr in background
            let stderr_handle = tokio::spawn(async move {
                let mut stderr_reader = BufReader::new(stderr);
                let mut stderr_buf = String::new();
                let _ =
                    tokio::io::AsyncReadExt::read_to_string(&mut stderr_reader, &mut stderr_buf)
                        .await;
                stderr_buf
            });

            let reader = BufReader::new(stdout);
            let mut lines = reader.lines();
            let mut saw_completed = false;

            let timed_out =
                tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), async {
                    while let Ok(Some(line)) = lines.next_line().await {
                        if line.trim().is_empty() {
                            continue;
                        }
                        let event = match normalizer.normalize(&line) {
                            Ok(Some(ev)) => ev,
                            Ok(None) => continue,
                            Err(_) => AcpEvent::Status {
                                text: line.chars().take(200).collect(),
                                ts: Utc::now(),
                            },
                        };
                        if event.is_terminal() {
                            saw_completed = true;
                        }
                        if tx.send(event).await.is_err() {
                            break;
                        }
                    }
                })
                .await
                .is_err();

            if timed_out {
                terminate_child(&mut child).await;
                let _ = tx
                    .send(AcpEvent::Error {
                        code: ErrorCode::Timeout,
                        message: format!("process timed out after {timeout_secs}s"),
                        ts: Utc::now(),
                    })
                    .await;
            } else if let Ok(exit_status) = child.wait().await {
                // Check exit code — emit error if non-zero and no TurnCompleted seen
                if !exit_status.success() && !saw_completed {
                    let stderr_text = stderr_handle.await.unwrap_or_default();
                    let message = if stderr_text.is_empty() {
                        format!("process exited with {exit_status}")
                    } else {
                        format!("process exited with {exit_status}: {}", stderr_text.trim())
                    };
                    let _ = tx
                        .send(AcpEvent::Error {
                            code: ErrorCode::ProcessExit,
                            message,
                            ts: Utc::now(),
                        })
                        .await;
                }
            }
        });

        Ok((child_pid, Box::pin(ReceiverStream::new(rx))))
    }

    async fn health(&self) -> Result<String> {
        let output = Command::new(self.command_name())
            .arg("--version")
            .output()
            .await?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            anyhow::bail!("{}: not found or failed", self.command_name())
        }
    }

    fn engine_kind(&self) -> &EngineKind {
        &self.kind
    }
}

async fn terminate_child(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        // Child was spawned in its own process group (process_group(0)),
        // so signaling -pid terminates the entire child process tree.
        let status = Command::new("kill")
            .args(["-TERM", "--", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        if status.is_ok_and(|s| s.success()) {
            if tokio::time::timeout(std::time::Duration::from_millis(500), child.wait())
                .await
                .is_ok()
            {
                return;
            }
            let _ = Command::new("kill")
                .args(["-KILL", "--", &format!("-{pid}")])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
        }
    }
    let _ = child.kill().await;
}
