use crate::session::record::SessionState;
use crate::session::repository::SessionRepository;
use anyhow::Result;

#[derive(Debug, clap::Args)]
pub struct ListArgs {
    /// Filter by engine
    #[arg(long)]
    pub engine: Option<String>,

    /// Filter by status (running, completed, failed, cancelled)
    #[arg(long)]
    pub status: Option<String>,

    /// Output format
    #[arg(long, default_value = "json")]
    pub format: super::run::OutputFormat,
}

pub async fn execute(args: ListArgs) -> Result<i32> {
    let repo = SessionRepository::new()?;

    let state_filter = match args.status.as_deref() {
        Some("running") => Some(SessionState::Running),
        Some("completed") => Some(SessionState::Completed),
        Some("failed") => Some(SessionState::Failed),
        Some("cancelled") => Some(SessionState::Cancelled),
        Some(other) => anyhow::bail!(
            "Unknown status filter: {other}. Valid: running, completed, failed, cancelled"
        ),
        None => None,
    };

    let records = repo.list(args.engine.as_deref(), state_filter)?;

    match args.format {
        super::run::OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&records)?);
        }
        super::run::OutputFormat::Text => {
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

    Ok(0)
}
