use clap::{Parser, Subcommand};

use acp_lite::cli::{cancel, list, run, status};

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
    Health {
        /// Engine to check (codex, gemini, claude)
        engine: Option<String>,
    },
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    let exit_code = match cli.command {
        Commands::Run(args) => run::execute(args).await,
        Commands::Status(args) => status::execute(args).await,
        Commands::Cancel(args) => cancel::execute(args).await,
        Commands::List(args) => list::execute(args).await,
        Commands::Health { engine } => health(engine).await,
    };

    match exit_code {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
    }
}

async fn health(engine: Option<String>) -> anyhow::Result<i32> {
    use acp_lite::driver::AnyDriver;
    use acp_lite::engine::{Engine, EngineKind};

    let engines = match engine {
        Some(e) => {
            let Ok(kind) = e.parse::<EngineKind>();
            vec![kind]
        }
        None => vec![EngineKind::Codex, EngineKind::Gemini, EngineKind::Claude],
    };

    let mut all_ok = true;
    for kind in engines {
        let driver = AnyDriver::for_kind(kind.clone());
        match driver.health().await {
            Ok(version) => println!("{kind}: {version}"),
            Err(e) => {
                eprintln!("{kind}: {e}");
                all_ok = false;
            }
        }
    }

    Ok(if all_ok { 0 } else { 1 })
}
