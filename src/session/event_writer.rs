//! Append-only JSONL event log writer for session runs.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::event::AcpEvent;
use crate::session::SessionId;

/// Writes normalized [`AcpEvent`] records as newline-delimited JSON (`<id>.jsonl`).
///
/// The underlying file descriptor and serialization buffer are reused across
/// calls to [`EventWriter::append`], avoiding repeated `open`/`close` syscalls
/// and per-event string allocations while flushing each line in a single write.
///
/// # Examples
///
/// ```
/// use acp_lite::event::{AcpEvent, Timestamp};
/// use acp_lite::session::{EventWriter, SessionId};
///
/// let dir = tempfile::tempdir().unwrap();
/// let id = SessionId::new("demo-session").unwrap();
/// let mut writer = EventWriter::new(dir.path(), &id);
/// writer.append(&AcpEvent::Status {
///     text: "started".to_owned(),
///     ts: Timestamp::now(),
/// }).unwrap();
/// assert!(writer.path().exists());
/// ```
#[derive(Debug)]
pub struct EventWriter {
    path: PathBuf,
    file: Option<File>,
    buf: Vec<u8>,
}

impl EventWriter {
    /// Creates a writer targeting `<base_dir>/<session_id>.jsonl`.
    ///
    /// The file is opened lazily on the first write.
    #[must_use]
    pub fn new(base_dir: &Path, session_id: &SessionId) -> Self {
        Self {
            path: base_dir.join(format!("{session_id}.jsonl")),
            file: None,
            buf: Vec::with_capacity(512),
        }
    }

    /// Serializes `event` as a single JSON line and appends it to the log file.
    pub fn append(&mut self, event: &AcpEvent) -> Result<()> {
        self.buf.clear();
        serde_json::to_writer(&mut self.buf, event)?;
        self.buf.push(b'\n');
        let file = ensure_file(&self.path, &mut self.file)?;
        file.write_all(&self.buf)?;
        Ok(())
    }

    /// Appends a pre-serialized JSON line (appending `\n` if not already present).
    pub fn append_raw_line(&mut self, line: &[u8]) -> Result<()> {
        let file = ensure_file(&self.path, &mut self.file)?;
        if line.ends_with(b"\n") {
            file.write_all(line)?;
        } else {
            self.buf.clear();
            self.buf.extend_from_slice(line);
            self.buf.push(b'\n');
            file.write_all(&self.buf)?;
        }
        Ok(())
    }

    /// Returns the path to the `.jsonl` event log file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn ensure_file<'a>(path: &Path, slot: &'a mut Option<File>) -> Result<&'a mut File> {
    if let Some(file) = slot {
        Ok(file)
    } else {
        let opened = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(slot.insert(opened))
    }
}
