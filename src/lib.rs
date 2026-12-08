//! Lightweight AI CLI orchestration — unified interface, swappable engine drivers.
//!
//! `acp-lite` provides a common asynchronous [`engine::Engine`] interface and
//! normalized [`event::AcpEvent`] schema across external AI coding CLIs
//! (`codex`, `gemini`, `claude`, and custom commands), together with local
//! session persistence (`session`) and a CLI frontend (`cli`).
//!
//! # Architecture
//!
//! - [`engine`]: Core [`engine::Engine`] trait, [`engine::EngineKind`],
//!   [`engine::RunConfig`], [`engine::Permission`], and [`engine::RunHandle`].
//! - [`driver`]: Driver implementations ([`driver::raw_cli::RawCliDriver`])
//!   behind static-dispatch [`driver::AnyDriver`].
//! - [`normalizer`]: Engine-specific line normalizers translating JSONL output
//!   into [`event::AcpEvent`].
//! - [`event`]: Unified [`event::AcpEvent`], [`event::TokenUsage`],
//!   [`event::StreamKind`], [`event::ErrorCode`], and [`event::Timestamp`].
//! - [`session`]: Validated [`session::SessionId`], [`session::SessionRecord`],
//!   atomic [`session::SessionRepository`], and append-only [`session::EventWriter`].
//! - [`error`]: Typed [`error::Error`] and [`error::Result`].
//! - [`cli`]: CLI argument definitions and command handlers used by the `acp-lite` binary.
//!
//! # Example
//!
//! ```no_run
//! use std::time::Duration;
//! use acp_lite::driver::AnyDriver;
//! use acp_lite::engine::{Engine, EngineKind, RunConfig};
//! use tokio_stream::StreamExt;
//!
//! # async fn demo() -> acp_lite::Result<()> {
//! let driver = AnyDriver::for_kind(EngineKind::Codex);
//! let config = RunConfig::default().with_timeout(Duration::from_secs(120));
//!
//! let mut handle = driver.run("Summarize this repository", &config).await?;
//! while let Some(event) = handle.events.next().await {
//!     println!("{}", serde_json::to_string(&event)?);
//! }
//! # Ok(())
//! # }
//! ```

pub mod cli;
pub mod driver;
pub mod engine;
pub mod error;
pub mod event;
pub mod normalizer;
pub mod session;

pub use error::{Error, Result};
