//! CLI binary entrypoint for `acp-lite`.

use std::process::ExitCode as ProcessExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

use acp_lite::cli::{ExitCode, cancel, health, list, run, status};

#[derive(Parser)]
#[command(name = "acp-lite", version, about = "Lightweight AI CLI orchestration")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run a prompt on an AI engine
    Run(run::RunArgs),
    /// Show session status
    Status(status::StatusArgs),
    /// Cancel a running session
    Cancel(cancel::CancelArgs),
    /// List sessions
    List(list::ListArgs),
    /// Check engine health
    Health(health::HealthArgs),
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ProcessExitCode {
    let cli = Cli::parse();

    match dispatch(cli.command).await {
        Ok(code) => code.into(),
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::GeneralError.into()
        }
    }
}

async fn dispatch(command: Commands) -> Result<ExitCode> {
    let code = match command {
        Commands::Run(args) => run::execute(args).await?,
        Commands::Status(args) => status::execute(&args)?,
        Commands::Cancel(args) => cancel::execute(args).await?,
        Commands::List(args) => list::execute(&args)?,
        Commands::Health(args) => health::execute(args).await?,
    };
    Ok(code)
}
