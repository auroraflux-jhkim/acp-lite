//! Filesystem-backed CRUD storage and TTL cleanup for [`SessionRecord`] files.

use std::cmp::Reverse;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::SignedDuration;

use super::id::SessionId;
use super::record::{SessionRecord, SessionState};
use crate::engine::EngineKind;
use crate::error::{Error, Result};
use crate::event::Timestamp;

/// Persists session metadata (`<id>.json`) and cleans up expired sessions.
///
/// # Examples
///
/// ```
/// use acp_lite::engine::EngineKind;
/// use acp_lite::session::{SessionId, SessionRecord, SessionRepository};
///
/// let dir = tempfile::tempdir().unwrap();
/// let repo = SessionRepository::from_path(dir.path().to_path_buf()).unwrap();
/// let id = SessionId::new("example-1").unwrap();
/// let record = SessionRecord::new(id.clone(), EngineKind::Codex, dir.path());
/// repo.save(&record).unwrap();
///
/// let loaded = repo.load(&id).unwrap();
/// assert_eq!(loaded.id, id);
/// ```
#[derive(Debug, Clone)]
pub struct SessionRepository {
    base_dir: PathBuf,
}

impl SessionRepository {
    /// Opens (and creates if missing) the default XDG session directory.
    ///
    /// Resolves `$XDG_DATA_HOME/acp-lite/sessions`, then
    /// `$HOME/.local/share/acp-lite/sessions`, falling back to
    /// `<temp_dir>/acp-lite/sessions`.
    pub fn new() -> Result<Self> {
        Self::from_path(default_sessions_dir())
    }

    /// Opens (and creates if missing) a repository rooted at `path`.
    pub fn from_path(path: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&path)?;
        Ok(Self { base_dir: path })
    }

    fn meta_path(&self, id: &SessionId) -> PathBuf {
        self.base_dir.join(format!("{id}.json"))
    }

    fn log_path(&self, id: &SessionId) -> PathBuf {
        self.base_dir.join(format!("{id}.jsonl"))
    }

    /// Atomically persists `record` via a temporary file and rename.
    pub fn save(&self, record: &SessionRecord) -> Result<()> {
        let path = self.meta_path(&record.id);
        let tmp = path.with_extension("json.tmp");
        let data = serde_json::to_vec_pretty(record)?;
        if let Err(err) = std::fs::write(&tmp, &data).and_then(|()| std::fs::rename(&tmp, &path)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(Error::Io(err));
        }
        Ok(())
    }

    /// Loads a session metadata record by [`SessionId`].
    ///
    /// Returns [`Error::SessionNotFound`] when no metadata file exists for `id`.
    pub fn load(&self, id: &SessionId) -> Result<SessionRecord> {
        let path = self.meta_path(id);
        match std::fs::read(&path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(err) if err.kind() == ErrorKind::NotFound => {
                Err(Error::SessionNotFound(id.to_string()))
            }
            Err(err) => Err(Error::Io(err)),
        }
    }

    /// Returns `true` if a metadata file exists for `id`.
    #[must_use]
    pub fn exists(&self, id: &SessionId) -> bool {
        self.meta_path(id).exists()
    }

    /// Deletes a session's metadata file and (best-effort) its `.jsonl` event log.
    pub fn delete(&self, id: &SessionId) -> Result<()> {
        let meta = self.meta_path(id);
        match std::fs::remove_file(&meta) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(Error::Io(err)),
        }
        // JSONL event log deletion is best-effort.
        let _ = std::fs::remove_file(self.log_path(id));
        Ok(())
    }

    /// Lists recorded sessions sorted newest-first, optionally filtered by engine and state.
    pub fn list(
        &self,
        engine: Option<&EngineKind>,
        state: Option<SessionState>,
    ) -> Result<Vec<SessionRecord>> {
        let mut records = Vec::new();
        for entry in std::fs::read_dir(&self.base_dir)? {
            let entry = entry?;
            let path = entry.path();
            if !is_json_file(&path) {
                continue;
            }
            let Ok(record) = load_from_path(&path) else {
                continue;
            };
            if engine.is_some_and(|eng| &record.engine != eng) {
                continue;
            }
            if state.is_some_and(|st| record.state != st) {
                continue;
            }
            records.push(record);
        }
        records.sort_by_key(|r| Reverse(r.created_at));
        Ok(records)
    }

    /// Deletes non-running sessions whose `last_turn_at` is older than `ttl`.
    ///
    /// Returns the number of removed sessions.
    pub fn cleanup(&self, ttl: Duration) -> Result<u32> {
        let cutoff = cutoff_timestamp(ttl);
        let mut cleaned = 0u32;
        for entry in std::fs::read_dir(&self.base_dir)? {
            let entry = entry?;
            let path = entry.path();
            if !is_json_file(&path) {
                continue;
            }
            if let Ok(record) = load_from_path(&path)
                && !record.is_running()
                && record.last_turn_at < cutoff
            {
                self.delete(&record.id)?;
                cleaned = cleaned.saturating_add(1);
            }
        }
        Ok(cleaned)
    }

    /// Returns the root directory where session files are stored.
    #[must_use]
    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }
}

fn is_json_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("json")
}

fn load_from_path(path: &Path) -> Result<SessionRecord> {
    let bytes = std::fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn cutoff_timestamp(ttl: Duration) -> Timestamp {
    SignedDuration::try_from(ttl)
        .ok()
        .and_then(|d| Timestamp::now().checked_sub(d).ok())
        .unwrap_or(Timestamp::MIN)
}

fn default_sessions_dir() -> PathBuf {
    if let Some(data_dir) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(data_dir).join("acp-lite/sessions")
    } else if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(home).join(".local/share/acp-lite/sessions")
    } else {
        std::env::temp_dir().join("acp-lite/sessions")
    }
}
