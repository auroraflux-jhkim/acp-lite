use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::Result;
use tokio_stream::StreamExt;

use crate::driver::AnyDriver;
use crate::engine::{Engine, EngineKind, Permission, RunConfig};
use crate::event::AcpEvent;
use crate::session::event_writer::EventWriter;
use crate::session::record::SessionRecord;
use crate::session::repository::SessionRepository;

#[derive(Debug, clap::Args)]
pub struct RunArgs {
    /// Engine name (codex, gemini, claude, or custom)
    pub engine: String,

    /// Prompt to send
    pub prompt: String,

    /// Working directory
    #[arg(long, default_value = ".")]
    pub cwd: PathBuf,

    /// Timeout in seconds
    #[arg(long, default_value = "600")]
    pub timeout: u64,

    /// Stream events as JSONL to stdout
    #[arg(long)]
    pub stream: bool,

    /// Output format
    #[arg(long, default_value = "json")]
    pub format: OutputFormat,

    /// Model override
    #[arg(long)]
    pub model: Option<String>,

    /// Permission mode (approve-reads, approve-all, deny-all)
    #[arg(long, default_value = "approve-reads")]
    pub permission: String,
}

#[derive(Debug, Clone, clap::ValueEnum)]
pub enum OutputFormat {
    Json,
    Text,
}

pub async fn execute(args: RunArgs) -> Result<i32> {
    if args.engine.trim().is_empty() {
        anyhow::bail!("Engine name cannot be empty");
    }
    // parse() is infallible — unknown names become Custom(name)
    let Ok(kind) = args.engine.parse::<EngineKind>();
    let cwd = if args.cwd.to_string_lossy() == "." {
        std::env::current_dir()?
    } else {
        match args.cwd.canonicalize() {
            Ok(path) if path.is_dir() => path,
            _ => {
                let err = serde_json::json!({
                    "type": "error",
                    "code": "MISSING_CWD",
                    "message": format!("Directory not found: {}", args.cwd.display()),
                });
                println!("{err}");
                return Ok(4);
            }
        }
    };

    // Validate cwd
    if !cwd.is_dir() {
        let err = serde_json::json!({
            "type": "error",
            "code": "MISSING_CWD",
            "message": format!("Directory not found: {}", cwd.display()),
        });
        println!("{err}");
        return Ok(4);
    }

    let permission = match args.permission.as_str() {
        "approve-reads" => Permission::ApproveReads,
        "approve-all" => Permission::ApproveAll,
        "deny-all" => Permission::DenyAll,
        other => anyhow::bail!(
            "Unknown permission mode: {other}. Valid: approve-reads, approve-all, deny-all"
        ),
    };

    let config = RunConfig {
        cwd,
        timeout_secs: args.timeout,
        model: args.model,
        permission,
        stream: args.stream,
    };

    let driver = AnyDriver::for_kind(kind.clone());

    // Session setup
    let repo = SessionRepository::new()?;
    let session_id = uuid::Uuid::new_v4().to_string();
    let mut record = SessionRecord::new(
        session_id.clone(),
        kind.to_string(),
        config.cwd.to_string_lossy().to_string(),
    );
    repo.save(&record)?;

    let event_writer = EventWriter::new(repo.base_dir(), &session_id);
    let start = Instant::now();

    // Run engine
    let stream_result = driver.run(&args.prompt, &config).await;
    let (child_pid, mut event_stream) = match stream_result {
        Ok(r) => r,
        Err(e) => {
            record.fail(e.to_string());
            repo.save(&record)?;
            let err = serde_json::json!({
                "type": "error",
                "code": "MISSING_COMMAND",
                "message": e.to_string(),
            });
            println!("{err}");
            return Ok(1);
        }
    };

    // Store pid for cancel support
    record.pid = child_pid;
    repo.save(&record)?;

    // Collect events
    let mut last_text = String::new();
    let mut exit_code = 0i32;

    let stdout = std::io::stdout();

    while let Some(event) = event_stream.next().await {
        // Write to JSONL log
        let _ = event_writer.append(&event);

        match &event {
            AcpEvent::TextDelta { text, .. } => {
                last_text.push_str(text);
            }
            AcpEvent::TurnCompleted { usage, .. } => {
                record.add_usage(usage);
            }
            AcpEvent::Error { code, message, .. } => {
                record.fail(message.clone());
                if *code == crate::event::ErrorCode::Timeout {
                    exit_code = 3;
                } else {
                    exit_code = 1;
                }
            }
            _ => {}
        }

        if args.stream {
            let line = serde_json::to_string(&event)?;
            let mut out = stdout.lock();
            writeln!(out, "{line}")?;
            out.flush()?;
        }
    }

    let duration_ms = start.elapsed().as_millis() as u64;
    record.duration_ms = Some(duration_ms);

    let was_cancelled = repo
        .load(&session_id)
        .ok()
        .is_some_and(|saved| saved.state == crate::session::record::SessionState::Cancelled);

    if was_cancelled {
        record.cancel();
        record.error = None;
    } else if exit_code == 0 {
        record.complete();
    }
    repo.save(&record)?;

    // Final output (non-stream mode)
    if !args.stream {
        match args.format {
            OutputFormat::Json => {
                let result = serde_json::json!({
                    "session_id": session_id,
                    "engine": kind.to_string(),
                    "state": format!("{:?}", record.state).to_lowercase(),
                    "text": last_text,
                    "usage": record.total_usage,
                    "duration_ms": duration_ms,
                });
                println!("{}", serde_json::to_string_pretty(&result)?);
            }
            OutputFormat::Text => {
                print!("{last_text}");
            }
        }
    }

    Ok(exit_code)
}
