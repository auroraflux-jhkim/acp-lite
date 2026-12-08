use anyhow::Result;
use std::future::Future;
use std::pin::Pin;
use tokio_stream::Stream;

use crate::event::AcpEvent;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineKind {
    Codex,
    Gemini,
    Claude,
    Custom(String),
}

impl std::fmt::Display for EngineKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineKind::Codex => write!(f, "codex"),
            EngineKind::Gemini => write!(f, "gemini"),
            EngineKind::Claude => write!(f, "claude"),
            EngineKind::Custom(name) => write!(f, "{name}"),
        }
    }
}

impl std::str::FromStr for EngineKind {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s {
            "codex" => EngineKind::Codex,
            "gemini" => EngineKind::Gemini,
            "claude" => EngineKind::Claude,
            other => EngineKind::Custom(other.to_string()),
        })
    }
}

pub type EventStream = Pin<Box<dyn Stream<Item = AcpEvent> + Send>>;

#[derive(Debug, Clone)]
pub struct RunConfig {
    pub cwd: std::path::PathBuf,
    pub timeout_secs: u64,
    pub model: Option<String>,
    pub permission: Permission,
    pub stream: bool,
}

#[derive(Debug, Clone, Default)]
pub enum Permission {
    #[default]
    ApproveReads,
    ApproveAll,
    DenyAll,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            cwd: std::env::current_dir().unwrap_or_default(),
            timeout_secs: 600,
            model: None,
            permission: Permission::default(),
            stream: false,
        }
    }
}

pub trait Engine: Send + Sync {
    /// Returns (child_pid, event_stream). pid enables cancel support.
    fn run<'a>(
        &'a self,
        prompt: &'a str,
        config: &'a RunConfig,
    ) -> impl Future<Output = Result<(Option<u32>, EventStream)>> + Send + 'a;

    fn health(&self) -> impl Future<Output = Result<String>> + Send + '_;

    fn engine_kind(&self) -> &EngineKind;
}
