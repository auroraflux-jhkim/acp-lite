//! Implementation of the `acp-lite cancel` subcommand.

use serde::Serialize;

use super::ExitCode;
use crate::driver::process::terminate_process_group;
use crate::error::{Error, Result};
use crate::session::{SessionId, SessionRepository, SessionState};

/// Command-line arguments for `acp-lite cancel`.
#[derive(Debug, clap::Args)]
pub struct CancelArgs {
    /// Session ID to cancel
    pub session_id: String,
}

#[derive(Serialize)]
struct CancelOutput<'a> {
    session_id: &'a SessionId,
    state: SessionState,
}

/// Executes `acp-lite cancel` and returns the appropriate [`ExitCode`].
pub async fn execute(args: CancelArgs) -> Result<ExitCode> {
    let repo = SessionRepository::new()?;

    let Ok(id) = args.session_id.parse::<SessionId>() else {
        eprintln!("Session not found: {}", args.session_id);
        return Ok(ExitCode::NotFound);
    };

    let mut record = match repo.load(&id) {
        Ok(record) => record,
        Err(Error::SessionNotFound(_)) => {
            eprintln!("Session not found: {}", args.session_id);
            return Ok(ExitCode::NotFound);
        }
        Err(err) => return Err(err),
    };

    if !record.is_running() {
        eprintln!("Session {id} is not running ({:?})", record.state);
        return Ok(ExitCode::Success);
    }

    if let Some(pid) = record.pid {
        terminate_process_group(pid).await;
    }

    record.cancel();
    repo.save(&record)?;

    let output = CancelOutput {
        session_id: &id,
        state: SessionState::Cancelled,
    };
    println!("{}", serde_json::to_string(&output)?);

    Ok(ExitCode::Success)
}
