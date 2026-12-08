//! Engine driver implementations and static-dispatch wrapper.

pub(crate) mod process;
pub mod raw_cli;

use crate::engine::{Engine, EngineKind, RunConfig, RunHandle};
use crate::error::Result;

/// Enum-dispatch wrapper over available [`Engine`] driver implementations.
///
/// Using an enum avoids object-safety constraints with `impl Future` trait
/// methods while keeping dispatch static and extensible for future native ACP
/// drivers.
#[derive(Debug)]
#[non_exhaustive]
pub enum AnyDriver {
    /// Subprocess CLI driver backed by JSONL normalization.
    RawCli(raw_cli::RawCliDriver),
}

impl AnyDriver {
    /// Constructs the default driver for the requested [`EngineKind`].
    #[must_use]
    pub fn for_kind(kind: EngineKind) -> Self {
        Self::RawCli(raw_cli::RawCliDriver::new(kind))
    }
}

impl Engine for AnyDriver {
    async fn run<'a>(&'a self, prompt: &'a str, config: &'a RunConfig) -> Result<RunHandle> {
        match self {
            Self::RawCli(driver) => driver.run(prompt, config).await,
        }
    }

    async fn health(&self) -> Result<String> {
        match self {
            Self::RawCli(driver) => driver.health().await,
        }
    }

    fn engine_kind(&self) -> &EngineKind {
        match self {
            Self::RawCli(driver) => driver.engine_kind(),
        }
    }
}
