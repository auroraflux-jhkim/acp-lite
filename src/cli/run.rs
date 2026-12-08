//! Implementation of the `acp-lite run` subcommand.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio_stream::StreamExt;

use super::ExitCode;
pub use super::OutputFormat;
use crate::driver::AnyDriver;
use crate::engine::{Engine, EngineKind, Permission, RunConfig};
use crate::error::Result;
use crate::event::{AcpEvent, ErrorCode, TokenUsage};
use crate::session::{EventWriter, SessionId, SessionRecord, SessionRepository, SessionState};

/// Command-line arguments for `acp-lite run`.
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
    pub permission: Permission,
}

#[derive(Serialize)]
struct CliErrorOutput<'a> {
    #[serde(rename = "type")]
    event_type: &'static str,
    code: ErrorCode,
    message: &'a str,
}

#[derive(Serialize)]
struct RunSummary<'a> {
    session_id: &'a SessionId,
    engine: &'a EngineKind,
    state: SessionState,
    text: &'a str,
    usage: TokenUsage,
    duration_ms: u64,
}

/// Executes `acp-lite run` and returns the appropriate [`ExitCode`].
pub async fn execute(args: RunArgs) -> Result<ExitCode> {
    let kind: EngineKind = args.engine.parse()?;
    let Some(cwd) = resolve_cwd(&args.cwd)? else {
        return Ok(ExitCode::NotFound);
    };

    let mut config = RunConfig::new(cwd)
        .with_timeout(Duration::from_secs(args.timeout))
        .with_permission(args.permission)
        .with_stream(args.stream);
    config.model = args.model;

    let repo = SessionRepository::new()?;
    let session_id = SessionId::generate();
    let mut record = SessionRecord::new(session_id.clone(), kind.clone(), config.cwd.clone());
    repo.save(&record)?;

    let mut event_writer = EventWriter::new(repo.base_dir(), &session_id);
    let start = Instant::now();

    let driver = AnyDriver::for_kind(kind.clone());
    let handle = match driver.run(&args.prompt, &config).await {
        Ok(handle) => handle,
        Err(err) => {
            let message = err.to_string();
            record.fail(message.clone());
            repo.save(&record)?;
            emit_json_error(ErrorCode::MissingCommand, &message)?;
            return Ok(ExitCode::GeneralError);
        }
    };

    record.pid = handle.pid;
    repo.save(&record)?;

    let (last_text, exit_code) =
        collect_events(handle.events, &mut event_writer, &mut record, args.stream).await?;

    let duration_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    finalize_session(&repo, &session_id, &mut record, duration_ms, exit_code)?;

    if !args.stream {
        render_final_output(
            args.format,
            &session_id,
            &kind,
            &record,
            &last_text,
            duration_ms,
        )?;
    }

    Ok(exit_code)
}

fn resolve_cwd(requested: &Path) -> Result<Option<PathBuf>> {
    let resolved = if requested == Path::new(".") {
        std::env::current_dir()?
    } else {
        match requested.canonicalize() {
            Ok(path) if path.is_dir() => path,
            _ => {
                let message = format!("Directory not found: {}", requested.display());
                emit_json_error(ErrorCode::MissingCwd, &message)?;
                return Ok(None);
            }
        }
    };

    if !resolved.is_dir() {
        let message = format!("Directory not found: {}", resolved.display());
        emit_json_error(ErrorCode::MissingCwd, &message)?;
        return Ok(None);
    }

    Ok(Some(resolved))
}

async fn collect_events(
    mut event_stream: crate::engine::EventStream,
    event_writer: &mut EventWriter,
    record: &mut SessionRecord,
    stream_to_stdout: bool,
) -> Result<(String, ExitCode)> {
    let mut last_text = String::new();
    let mut exit_code = ExitCode::Success;
    let mut line_buf = Vec::with_capacity(512);
    let stdout = std::io::stdout();

    while let Some(event) = event_stream.next().await {
        line_buf.clear();
        serde_json::to_writer(&mut line_buf, &event)?;
        line_buf.push(b'\n');

        let _ = event_writer.append_raw_line(&line_buf);

        match &event {
            AcpEvent::TextDelta { text, .. } => {
                last_text.push_str(text);
            }
            AcpEvent::TurnCompleted { usage, .. } => {
                record.add_usage(usage);
            }
            AcpEvent::Error { code, message, .. } => {
                record.fail(message.clone());
                exit_code = if *code == ErrorCode::Timeout {
                    ExitCode::Timeout
                } else {
                    ExitCode::GeneralError
                };
            }
            _ => {}
        }

        if stream_to_stdout {
            let mut out = stdout.lock();
            out.write_all(&line_buf)?;
            out.flush()?;
        }
    }

    Ok((last_text, exit_code))
}

fn finalize_session(
    repo: &SessionRepository,
    session_id: &SessionId,
    record: &mut SessionRecord,
    duration_ms: u64,
    exit_code: ExitCode,
) -> Result<()> {
    record.duration_ms = Some(duration_ms);

    let was_cancelled = repo
        .load(session_id)
        .is_ok_and(|saved| saved.state == SessionState::Cancelled);

    if was_cancelled {
        record.cancel();
        record.error = None;
    } else if exit_code == ExitCode::Success {
        record.complete();
    }

    repo.save(record)
}

fn render_final_output(
    format: OutputFormat,
    session_id: &SessionId,
    kind: &EngineKind,
    record: &SessionRecord,
    text: &str,
    duration_ms: u64,
) -> Result<()> {
    match format {
        OutputFormat::Json => {
            let summary = RunSummary {
                session_id,
                engine: kind,
                state: record.state,
                text,
                usage: record.total_usage,
                duration_ms,
            };
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
        OutputFormat::Text => {
            print!("{text}");
        }
    }
    Ok(())
}

fn emit_json_error(code: ErrorCode, message: &str) -> Result<()> {
    let payload = CliErrorOutput {
        event_type: "error",
        code,
        message,
    };
    println!("{}", serde_json::to_string(&payload)?);
    Ok(())
}
