use crate::event::AcpEvent;
use anyhow::Result;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

pub struct EventWriter {
    path: PathBuf,
}

impl EventWriter {
    pub fn new(base_dir: &std::path::Path, session_id: &str) -> Self {
        Self {
            path: base_dir.join(format!("{session_id}.jsonl")),
        }
    }

    pub fn append(&self, event: &AcpEvent) -> Result<()> {
        let line = serde_json::to_string(event)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "{line}")?;
        Ok(())
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}
