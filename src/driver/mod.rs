pub mod raw_cli;

use anyhow::Result;

use crate::engine::{Engine, EngineKind, EventStream, RunConfig};

/// Enum dispatch wrapper — avoids dyn Engine (RPITIT incompatible with object safety)
pub enum AnyDriver {
    RawCli(raw_cli::RawCliDriver),
}

impl AnyDriver {
    pub fn for_kind(kind: EngineKind) -> Self {
        AnyDriver::RawCli(raw_cli::RawCliDriver::new(kind))
    }
}

impl Engine for AnyDriver {
    async fn run<'a>(
        &'a self,
        prompt: &'a str,
        config: &'a RunConfig,
    ) -> Result<(Option<u32>, EventStream)> {
        match self {
            AnyDriver::RawCli(d) => d.run(prompt, config).await,
        }
    }

    async fn health(&self) -> Result<String> {
        match self {
            AnyDriver::RawCli(d) => d.health().await,
        }
    }

    fn engine_kind(&self) -> &EngineKind {
        match self {
            AnyDriver::RawCli(d) => d.engine_kind(),
        }
    }
}
