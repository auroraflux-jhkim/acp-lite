//! Implementation of the `acp-lite list` subcommand.

use super::{ExitCode, OutputFormat};
use crate::engine::EngineKind;
use crate::error::Result;
use crate::session::{SessionRepository, SessionState};

/// Command-line arguments for `acp-lite list`.
#[derive(Debug, clap::Args)]
pub struct ListArgs {
    /// Filter by engine
    #[arg(long)]
    pub engine: Option<String>,

    /// Filter by status (running, completed, failed, cancelled)
    #[arg(long)]
    pub status: Option<SessionState>,

    /// Output format
    #[arg(long, default_value = "json")]
    pub format: OutputFormat,
}

/// Executes `acp-lite list` and returns the appropriate [`ExitCode`].
pub fn execute(args: &ListArgs) -> Result<ExitCode> {
    let repo = SessionRepository::new()?;
    let engine_filter = args
        .engine
        .as_deref()
        .map(str::parse::<EngineKind>)
        .transpose()?;

    let records = repo.list(engine_filter.as_ref(), args.status)?;

    match args.format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&records)?);
        }
        OutputFormat::Text => {
            for r in &records {
                println!(
                    "{}\t{}\t{:?}\t{}\t{}ms",
                    r.id,
                    r.engine,
                    r.state,
                    r.last_turn_at,
                    r.duration_ms.unwrap_or(0)
                );
            }
        }
    }

    Ok(ExitCode::Success)
}
