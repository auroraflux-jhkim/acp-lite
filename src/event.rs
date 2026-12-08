//! Unified normalized event schema emitted by all engine drivers.

use std::ops::AddAssign;

use serde::{Deserialize, Serialize};

use crate::engine::EngineKind;

/// UTC timestamp type used across events and session records.
pub use jiff::Timestamp;

/// Token usage counters reported at the end of a turn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    /// Prompt/input tokens consumed.
    pub input_tokens: u64,
    /// Completion/output tokens generated.
    pub output_tokens: u64,
    /// Input tokens served from prompt cache.
    pub cached_tokens: u64,
}

impl AddAssign<&Self> for TokenUsage {
    fn add_assign(&mut self, rhs: &Self) {
        self.input_tokens = self.input_tokens.saturating_add(rhs.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(rhs.output_tokens);
        self.cached_tokens = self.cached_tokens.saturating_add(rhs.cached_tokens);
    }
}

impl AddAssign for TokenUsage {
    fn add_assign(&mut self, rhs: Self) {
        *self += &rhs;
    }
}

/// Logical channel for a [`AcpEvent::TextDelta`] payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum StreamKind {
    /// Primary assistant response text.
    Output,
    /// Model reasoning / thinking text.
    Reasoning,
}

/// Machine-readable error code emitted in [`AcpEvent::Error`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum ErrorCode {
    /// The child process exceeded the configured timeout.
    Timeout,
    /// The child process exited with a non-zero status without completing a turn.
    ProcessExit,
    /// The engine executable could not be found or spawned.
    MissingCommand,
    /// The requested working directory does not exist.
    MissingCwd,
    /// A session or process handle was invalid.
    InvalidHandle,
    /// Acquiring a lock timed out.
    LockTimeout,
    /// The engine itself reported an error event.
    AgentError,
    /// An unclassified error occurred.
    Unknown,
}

/// Normalized event emitted by an [`Engine`](crate::engine::Engine) stream.
///
/// Serializes as an internally tagged JSON object with `"type"` in `snake_case`.
///
/// # Examples
///
/// ```
/// use acp_lite::event::{AcpEvent, StreamKind, Timestamp};
///
/// let event = AcpEvent::TextDelta {
///     text: "hello".to_owned(),
///     stream: StreamKind::Output,
///     ts: Timestamp::now(),
/// };
/// assert!(!event.is_terminal());
/// let json = serde_json::to_string(&event).unwrap();
/// assert!(json.contains(r#""type":"text_delta""#));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum AcpEvent {
    /// Emitted when an engine initializes a session or turn.
    TurnStarted {
        /// Engine that started the turn.
        engine: EngineKind,
        /// Engine-native session or thread identifier.
        session_id: String,
        /// UTC timestamp when the event was recorded.
        ts: Timestamp,
    },
    /// Incremental or completed text output from the assistant.
    TextDelta {
        /// Text chunk content.
        text: String,
        /// Whether this chunk is primary output or reasoning.
        stream: StreamKind,
        /// UTC timestamp when the event was recorded.
        ts: Timestamp,
    },
    /// A tool or shell command invocation reported by the engine.
    ToolCall {
        /// Tool or command name.
        name: String,
        /// Engine-reported execution status (e.g. `in_progress`, `completed`).
        status: String,
        /// Process exit code, when available.
        exit_code: Option<i32>,
        /// Captured tool output, when available.
        output: String,
        /// UTC timestamp when the event was recorded.
        ts: Timestamp,
    },
    /// Emitted when a turn finishes normally.
    TurnCompleted {
        /// Token usage reported for the turn.
        usage: TokenUsage,
        /// Optional duration in milliseconds reported by the engine.
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        /// UTC timestamp when the event was recorded.
        ts: Timestamp,
    },
    /// Unstructured or unrecognized status line from the engine.
    Status {
        /// Status message text (bounded in length).
        text: String,
        /// UTC timestamp when the event was recorded.
        ts: Timestamp,
    },
    /// Error emitted by either the engine or the driver.
    Error {
        /// Machine-readable error code.
        code: ErrorCode,
        /// Human-readable error message.
        message: String,
        /// UTC timestamp when the event was recorded.
        ts: Timestamp,
    },
}

impl AcpEvent {
    /// Returns `true` if this event terminates a turn (`TurnCompleted` or `Error`).
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        matches!(self, Self::TurnCompleted { .. } | Self::Error { .. })
    }

    /// Returns the UTC timestamp attached to this event.
    #[must_use]
    pub const fn ts(&self) -> Timestamp {
        match self {
            Self::TurnStarted { ts, .. }
            | Self::TextDelta { ts, .. }
            | Self::ToolCall { ts, .. }
            | Self::TurnCompleted { ts, .. }
            | Self::Status { ts, .. }
            | Self::Error { ts, .. } => *ts,
        }
    }
}
