use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AcpEvent {
    TurnStarted {
        engine: String,
        session_id: String,
        ts: DateTime<Utc>,
    },
    TextDelta {
        text: String,
        stream: StreamKind,
        ts: DateTime<Utc>,
    },
    ToolCall {
        name: String,
        status: String,
        exit_code: Option<i32>,
        output: String,
        ts: DateTime<Utc>,
    },
    TurnCompleted {
        usage: TokenUsage,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        ts: DateTime<Utc>,
    },
    Status {
        text: String,
        ts: DateTime<Utc>,
    },
    Error {
        code: ErrorCode,
        message: String,
        ts: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    Output,
    Reasoning,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    Timeout,
    ProcessExit,
    MissingCommand,
    MissingCwd,
    InvalidHandle,
    LockTimeout,
    AgentError,
    Unknown,
}

impl AcpEvent {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            AcpEvent::TurnCompleted { .. } | AcpEvent::Error { .. }
        )
    }

    pub fn ts(&self) -> &DateTime<Utc> {
        match self {
            AcpEvent::TurnStarted { ts, .. }
            | AcpEvent::TextDelta { ts, .. }
            | AcpEvent::ToolCall { ts, .. }
            | AcpEvent::TurnCompleted { ts, .. }
            | AcpEvent::Status { ts, .. }
            | AcpEvent::Error { ts, .. } => ts,
        }
    }
}
