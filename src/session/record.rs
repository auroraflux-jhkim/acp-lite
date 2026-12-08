use crate::event::TokenUsage;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    pub engine: String,
    pub state: SessionState,
    pub cwd: String,
    pub created_at: DateTime<Utc>,
    pub last_turn_at: DateTime<Utc>,
    pub turn_count: u32,
    pub pid: Option<u32>,
    pub total_usage: TokenUsage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl SessionRecord {
    pub fn new(id: String, engine: String, cwd: String) -> Self {
        let now = Utc::now();
        Self {
            id,
            engine,
            state: SessionState::Running,
            cwd,
            created_at: now,
            last_turn_at: now,
            turn_count: 1,
            pid: None,
            total_usage: TokenUsage::default(),
            duration_ms: None,
            error: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.state == SessionState::Running
    }

    pub fn complete(&mut self) {
        self.state = SessionState::Completed;
        self.last_turn_at = Utc::now();
    }

    pub fn fail(&mut self, error: String) {
        self.state = SessionState::Failed;
        self.error = Some(error);
        self.last_turn_at = Utc::now();
    }

    pub fn cancel(&mut self) {
        self.state = SessionState::Cancelled;
        self.last_turn_at = Utc::now();
    }

    pub fn add_usage(&mut self, usage: &TokenUsage) {
        self.total_usage.input_tokens += usage.input_tokens;
        self.total_usage.output_tokens += usage.output_tokens;
        self.total_usage.cached_tokens += usage.cached_tokens;
    }
}
