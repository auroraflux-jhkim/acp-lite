//! Typed library error definitions for `acp-lite`.

use std::path::PathBuf;

/// Error type returned by `acp-lite` library operations.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A session identifier was empty or contained disallowed characters.
    #[error("invalid session id `{0}`: must be non-empty ASCII alphanumeric, `-`, or `_`")]
    InvalidSessionId(String),

    /// An engine name was empty or whitespace-only.
    #[error("engine name cannot be empty")]
    InvalidEngineName,

    /// An unrecognized permission mode string was supplied.
    #[error("unknown permission mode: {0}. Valid: approve-reads, approve-all, deny-all")]
    InvalidPermission(String),

    /// An unrecognized session status filter string was supplied.
    #[error("unknown status filter: {0}. Valid: running, completed, failed, cancelled")]
    InvalidSessionState(String),

    /// The requested session does not exist in the repository.
    #[error("session not found: {0}")]
    SessionNotFound(String),

    /// The configured working directory does not exist or is not a directory.
    #[error("directory not found: {}", .0.display())]
    MissingCwd(PathBuf),

    /// Spawning the underlying engine command failed.
    #[error("failed to spawn `{command}`: {source}")]
    SpawnFailed {
        /// The command name or path that failed to spawn.
        command: String,
        /// The underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// The engine health check failed.
    #[error("{command}: {reason}")]
    HealthCheckFailed {
        /// The command name or path that was checked.
        command: String,
        /// Human-readable explanation of the failure.
        reason: String,
    },

    /// A child process standard stream pipe could not be captured.
    #[error("failed to capture child {stream}")]
    PipeUnavailable {
        /// Name of the stream (`stdout` or `stderr`).
        stream: &'static str,
    },

    /// An underlying I/O error occurred.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Serializing or deserializing JSON failed.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Convenience result alias using [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
