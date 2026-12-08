//! Session metadata record and lifecycle state transitions.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::id::SessionId;
use crate::engine::EngineKind;
use crate::error::{Error, Result};
use crate::event::{Timestamp, TokenUsage};

/// Lifecycle state of a recorded session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SessionState {
    /// The session process is currently executing.
    Running,
    /// The session finished successfully.
    Completed,
    /// The session ended with an error or timeout.
    Failed,
    /// The session was cancelled by a user or caller.
    Cancelled,
}

impl SessionState {
    /// Returns the lowercase `snake_case` representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for SessionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SessionState {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "running" => Ok(Self::Running),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            other => Err(Error::InvalidSessionState(other.to_owned())),
        }
    }
}

/// Persisted metadata for a single `acp-lite` execution session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRecord {
    /// Unique session identifier.
    pub id: SessionId,
    /// Engine invoked for this session.
    pub engine: EngineKind,
    /// Current lifecycle state.
    pub state: SessionState,
    /// Working directory where the session ran.
    pub cwd: PathBuf,
    /// UTC timestamp when the session was created.
    pub created_at: Timestamp,
    /// UTC timestamp of the most recent state update.
    pub last_turn_at: Timestamp,
    /// Number of turns recorded in this session.
    pub turn_count: u32,
    /// Child process ID while running, if available.
    pub pid: Option<u32>,
    /// Cumulative token usage across all turns.
    pub total_usage: TokenUsage,
    /// Total wall-clock duration in milliseconds, once completed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Failure message, when [`SessionState::Failed`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl SessionRecord {
    /// Creates a new session record in the [`SessionState::Running`] state.
    #[must_use]
    pub fn new(id: SessionId, engine: EngineKind, cwd: impl Into<PathBuf>) -> Self {
        let now = Timestamp::now();
        Self {
            id,
            engine,
            state: SessionState::Running,
            cwd: cwd.into(),
            created_at: now,
            last_turn_at: now,
            turn_count: 1,
            pid: None,
            total_usage: TokenUsage::default(),
            duration_ms: None,
            error: None,
        }
    }

    /// Returns `true` if the session is still in [`SessionState::Running`].
    #[must_use]
    pub const fn is_running(&self) -> bool {
        matches!(self.state, SessionState::Running)
    }

    /// Marks the session as [`SessionState::Completed`] and updates `last_turn_at`.
    pub fn complete(&mut self) {
        self.state = SessionState::Completed;
        self.last_turn_at = Timestamp::now();
    }

    /// Marks the session as [`SessionState::Failed`] with `error` and updates `last_turn_at`.
    pub fn fail(&mut self, error: impl Into<String>) {
        self.state = SessionState::Failed;
        self.error = Some(error.into());
        self.last_turn_at = Timestamp::now();
    }

    /// Marks the session as [`SessionState::Cancelled`] and updates `last_turn_at`.
    pub fn cancel(&mut self) {
        self.state = SessionState::Cancelled;
        self.last_turn_at = Timestamp::now();
    }

    /// Accumulates token usage from a completed turn.
    pub fn add_usage(&mut self, usage: &TokenUsage) {
        self.total_usage += usage;
    }
}
