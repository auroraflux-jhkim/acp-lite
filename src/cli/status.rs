use crate::session::repository::SessionRepository;
use anyhow::Result;

#[derive(Debug, clap::Args)]
pub struct StatusArgs {
    /// Session ID (omit to show all)
    pub session_id: Option<String>,

    /// Output format
    #[arg(long, default_value = "json")]
    pub format: super::run::OutputFormat,
}

pub async fn execute(args: StatusArgs) -> Result<i32> {
    let repo = SessionRepository::new()?;

    match args.session_id {
        Some(id) => match repo.load(&id) {
            Ok(record) => {
                match args.format {
                    super::run::OutputFormat::Json => {
                        println!("{}", serde_json::to_string_pretty(&record)?);
                    }
                    super::run::OutputFormat::Text => {
                        println!(
                            "{}\t{}\t{:?}\t{}",
                            record.id, record.engine, record.state, record.last_turn_at
                        );
                    }
                }
                Ok(0)
            }
            Err(_) => {
                eprintln!("Session not found: {id}");
                Ok(4)
            }
        },
        None => {
            let records = repo.list(None, None)?;
            match args.format {
                super::run::OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&records)?);
                }
                super::run::OutputFormat::Text => {
                    for r in &records {
                        println!("{}\t{}\t{:?}\t{}", r.id, r.engine, r.state, r.last_turn_at);
                    }
                }
            }
            Ok(0)
        }
    }
}
