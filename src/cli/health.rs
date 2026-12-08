//! Implementation of the `acp-lite health` subcommand.

use super::ExitCode;
use crate::driver::AnyDriver;
use crate::engine::{Engine, EngineKind};
use crate::error::Result;

/// Command-line arguments for `acp-lite health`.
#[derive(Debug, clap::Args)]
pub struct HealthArgs {
    /// Engine to check (codex, gemini, claude)
    pub engine: Option<String>,
}

/// Executes `acp-lite health` and returns the appropriate [`ExitCode`].
pub async fn execute(args: HealthArgs) -> Result<ExitCode> {
    let engines = match args.engine {
        Some(raw) => vec![raw.parse::<EngineKind>()?],
        None => vec![EngineKind::Codex, EngineKind::Gemini, EngineKind::Claude],
    };

    let mut all_ok = true;
    for kind in engines {
        let driver = AnyDriver::for_kind(kind.clone());
        match driver.health().await {
            Ok(version) => println!("{kind}: {version}"),
            Err(err) => {
                eprintln!("{kind}: {err}");
                all_ok = false;
            }
        }
    }

    Ok(if all_ok {
        ExitCode::Success
    } else {
        ExitCode::GeneralError
    })
}
