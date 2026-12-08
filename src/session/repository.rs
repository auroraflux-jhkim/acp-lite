use super::record::{SessionRecord, SessionState};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub struct SessionRepository {
    base_dir: PathBuf,
}

impl SessionRepository {
    pub fn new() -> Result<Self> {
        let base_dir = default_sessions_dir();
        std::fs::create_dir_all(&base_dir)?;
        Ok(Self { base_dir })
    }

    pub fn from_path(path: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&path)?;
        Ok(Self { base_dir: path })
    }

    fn meta_path(&self, id: &str) -> PathBuf {
        self.base_dir.join(format!("{id}.json"))
    }

    fn log_path(&self, id: &str) -> PathBuf {
        self.base_dir.join(format!("{id}.jsonl"))
    }

    pub fn save(&self, record: &SessionRecord) -> Result<()> {
        let path = self.meta_path(&record.id);
        let tmp = path.with_extension("json.tmp");
        let data = serde_json::to_string_pretty(record)?;
        std::fs::write(&tmp, &data)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn load(&self, id: &str) -> Result<SessionRecord> {
        let path = self.meta_path(id);
        let data =
            std::fs::read_to_string(&path).with_context(|| format!("Session not found: {id}"))?;
        Ok(serde_json::from_str(&data)?)
    }

    pub fn exists(&self, id: &str) -> bool {
        self.meta_path(id).exists()
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let meta = self.meta_path(id);
        if meta.exists() {
            std::fs::remove_file(&meta)
                .with_context(|| format!("Failed to delete session metadata: {id}"))?;
        }
        // JSONL log is best-effort
        let _ = std::fs::remove_file(self.log_path(id));
        Ok(())
    }

    pub fn list(
        &self,
        engine: Option<&str>,
        state: Option<SessionState>,
    ) -> Result<Vec<SessionRecord>> {
        let mut records = Vec::new();
        for entry in std::fs::read_dir(&self.base_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(record) = self.load_from_path(&path) {
                if engine.is_some_and(|eng| record.engine != eng) {
                    continue;
                }
                if state.as_ref().is_some_and(|st| &record.state != st) {
                    continue;
                }
                records.push(record);
            }
        }
        records.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(records)
    }

    fn load_from_path(&self, path: &Path) -> Result<SessionRecord> {
        let data = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&data)?)
    }

    pub fn cleanup(&self, ttl_hours: u64) -> Result<u32> {
        let cutoff = chrono::Utc::now() - chrono::Duration::hours(ttl_hours as i64);
        let mut cleaned = 0u32;
        for entry in std::fs::read_dir(&self.base_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(record) = self.load_from_path(&path)
                && !record.is_running()
                && record.last_turn_at < cutoff
            {
                let id = record.id.clone();
                self.delete(&id)?;
                cleaned += 1;
            }
        }
        Ok(cleaned)
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }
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
