//! Core engine abstraction, configuration, and execution handles.

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use tokio_stream::Stream;

use crate::error::{Error, Result};
use crate::event::AcpEvent;

/// Default execution timeout (10 minutes).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);

/// Identifies which AI CLI engine to invoke.
///
/// Built-in variants (`Codex`, `Gemini`, `Claude`) map to dedicated CLI flag
/// conventions and output normalizers. Any other non-empty command name parses
/// as [`EngineKind::Custom`].
///
/// # Examples
///
/// ```
/// use acp_lite::engine::EngineKind;
///
/// let codex: EngineKind = "codex".parse().unwrap();
/// assert_eq!(codex, EngineKind::Codex);
/// assert_eq!(codex.as_str(), "codex");
///
/// let custom: EngineKind = "my-agent".parse().unwrap();
/// assert_eq!(custom.as_str(), "my-agent");
/// assert!("   ".parse::<EngineKind>().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EngineKind {
    /// `OpenAI` Codex CLI (`codex`).
    Codex,
    /// Google Gemini CLI (`gemini`).
    Gemini,
    /// Anthropic Claude Code CLI (`claude`).
    Claude,
    /// Arbitrary custom command invoked as `<command> -p <prompt>`.
    Custom(String),
}

impl EngineKind {
    /// Creates a custom engine kind after validating that `name` is not blank.
    pub fn custom(name: impl Into<String>) -> Result<Self> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(Error::InvalidEngineName);
        }
        Ok(Self::Custom(name))
    }

    /// Returns the canonical command name for this engine.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::Claude => "claude",
            Self::Custom(name) => name.as_str(),
        }
    }
}

impl fmt::Display for EngineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EngineKind {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        if s.trim().is_empty() {
            return Err(Error::InvalidEngineName);
        }
        Ok(match s {
            "codex" => Self::Codex,
            "gemini" => Self::Gemini,
            "claude" => Self::Claude,
            other => Self::Custom(other.to_owned()),
        })
    }
}

impl Serialize for EngineKind {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EngineKind {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        raw.parse().map_err(serde::de::Error::custom)
    }
}

/// Boxed asynchronous stream of normalized [`AcpEvent`] items.
pub type EventStream = Pin<Box<dyn Stream<Item = AcpEvent> + Send>>;

/// Handle returned when an [`Engine`] run starts.
///
/// Carries the child process ID (when backed by an OS subprocess, used for
/// external cancellation) alongside the live [`EventStream`].
#[non_exhaustive]
pub struct RunHandle {
    /// OS process ID of the spawned child, if applicable.
    pub pid: Option<u32>,
    /// Stream of normalized events emitted by the engine.
    pub events: EventStream,
}

impl RunHandle {
    /// Creates a new run handle from an optional PID and event stream.
    #[must_use]
    pub fn new(pid: Option<u32>, events: EventStream) -> Self {
        Self { pid, events }
    }

    /// Consumes the handle and returns `(pid, events)`.
    pub fn into_parts(self) -> (Option<u32>, EventStream) {
        (self.pid, self.events)
    }
}

impl fmt::Debug for RunHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunHandle")
            .field("pid", &self.pid)
            .finish_non_exhaustive()
    }
}

/// Permission policy requested for an engine run.
///
/// Currently mapped to engine-specific flags for `codex`; see the crate
/// documentation for per-engine behavior.
///
/// # Examples
///
/// ```
/// use acp_lite::engine::Permission;
///
/// let perm: Permission = "approve-all".parse().unwrap();
/// assert_eq!(perm, Permission::ApproveAll);
/// assert_eq!(perm.to_string(), "approve-all");
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Permission {
    /// Allow read operations without prompting (default).
    #[default]
    ApproveReads,
    /// Allow all operations without prompting or sandboxing.
    ApproveAll,
    /// Restrict the engine to read-only access.
    DenyAll,
}

impl Permission {
    /// Returns the CLI kebab-case string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ApproveReads => "approve-reads",
            Self::ApproveAll => "approve-all",
            Self::DenyAll => "deny-all",
        }
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Permission {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "approve-reads" => Ok(Self::ApproveReads),
            "approve-all" => Ok(Self::ApproveAll),
            "deny-all" => Ok(Self::DenyAll),
            other => Err(Error::InvalidPermission(other.to_owned())),
        }
    }
}

/// Execution options for a single [`Engine::run`] invocation.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use acp_lite::engine::{Permission, RunConfig};
///
/// let config = RunConfig::new("/tmp")
///     .with_timeout(Duration::from_secs(120))
///     .with_model("o3")
///     .with_permission(Permission::DenyAll)
///     .with_stream(true);
///
/// assert_eq!(config.timeout, Duration::from_secs(120));
/// assert_eq!(config.model.as_deref(), Some("o3"));
/// assert_eq!(config.permission, Permission::DenyAll);
/// assert!(config.stream);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RunConfig {
    /// Working directory for the child process.
    pub cwd: PathBuf,
    /// Maximum allowed execution duration before terminating the process.
    pub timeout: Duration,
    /// Optional model identifier override passed to the engine.
    pub model: Option<String>,
    /// Permission mode for the engine run.
    pub permission: Permission,
    /// Whether callers intend to stream events incrementally.
    pub stream: bool,
}

impl RunConfig {
    /// Creates a configuration targeting `cwd` with default timeout and permission settings.
    #[must_use]
    pub fn new(cwd: impl Into<PathBuf>) -> Self {
        Self {
            cwd: cwd.into(),
            timeout: DEFAULT_TIMEOUT,
            model: None,
            permission: Permission::default(),
            stream: false,
        }
    }

    /// Sets the maximum execution timeout.
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Sets an optional model override.
    #[must_use]
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Sets the permission mode.
    #[must_use]
    pub const fn with_permission(mut self, permission: Permission) -> Self {
        self.permission = permission;
        self
    }

    /// Sets whether streaming output is enabled.
    #[must_use]
    pub const fn with_stream(mut self, stream: bool) -> Self {
        self.stream = stream;
        self
    }
}

impl Default for RunConfig {
    fn default() -> Self {
        Self::new(std::env::current_dir().unwrap_or_default())
    }
}

/// Unified asynchronous interface implemented by all engine drivers.
pub trait Engine: Send + Sync {
    /// Starts executing `prompt` under `config` and returns a [`RunHandle`].
    fn run<'a>(
        &'a self,
        prompt: &'a str,
        config: &'a RunConfig,
    ) -> impl Future<Output = Result<RunHandle>> + Send + 'a;

    /// Verifies that the engine is installed and returns its version string.
    fn health(&self) -> impl Future<Output = Result<String>> + Send + '_;

    /// Returns the [`EngineKind`] serviced by this driver.
    fn engine_kind(&self) -> &EngineKind;
}
