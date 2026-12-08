//! Implementation of the `acp-lite status` subcommand.

use super::{ExitCode, OutputFormat};
use crate::error::{Error, Result};
use crate::session::{SessionId, SessionRepository};

/// Command-line arguments for `acp-lite status`.
#[derive(Debug, clap::Args)]
pub struct StatusArgs {
    /// Session ID (omit to show all)
    pub session_id: Option<String>,

    /// Output format
    #[arg(long, default_value = "json")]
    pub format: OutputFormat,
}

/// Executes `acp-lite status` and returns the appropriate [`ExitCode`].
pub fn execute(args: &StatusArgs) -> Result<ExitCode> {
    let repo = SessionRepository::new()?;

    if let Some(raw_id) = args.session_id.as_deref() {
        let Ok(id) = raw_id.parse::<SessionId>() else {
            eprintln!("Session not found: {raw_id}");
            return Ok(ExitCode::NotFound);
        };
        match repo.load(&id) {
            Ok(record) => {
                match args.format {
                    OutputFormat::Json => {
                        println!("{}", serde_json::to_string_pretty(&record)?);
                    }
                    OutputFormat::Text => {
                        println!(
                            "{}\t{}\t{:?}\t{}",
                            record.id, record.engine, record.state, record.last_turn_at
                        );
                    }
                }
                Ok(ExitCode::Success)
            }
            Err(Error::SessionNotFound(_)) => {
                eprintln!("Session not found: {raw_id}");
                Ok(ExitCode::NotFound)
            }
            Err(err) => Err(err),
        }
    } else {
        let records = repo.list(None, None)?;
        match args.format {
            OutputFormat::Json => {
                println!("{}", serde_json::to_string_pretty(&records)?);
            }
            OutputFormat::Text => {
                for r in &records {
                    println!("{}\t{}\t{:?}\t{}", r.id, r.engine, r.state, r.last_turn_at);
                }
            }
        }
        Ok(ExitCode::Success)
    }
}
