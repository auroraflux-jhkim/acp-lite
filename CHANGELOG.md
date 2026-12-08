# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Typed library error enum `acp_lite::Error` and alias `acp_lite::Result<T>` powered by `thiserror` (`src/error.rs`).
- Validated `SessionId` newtype (`acp_lite::session::SessionId`) rejecting empty strings and path-traversal characters.
- `RunHandle` struct returned by `Engine::run` with named `pid` and `events` fields (plus `into_parts()`).
- Builder methods on `RunConfig` (`RunConfig::new`, `with_timeout`, `with_model`, `with_permission`, `with_stream`).
- Static-dispatch `AnyNormalizer` enum (`acp_lite::normalizer::AnyNormalizer`).
- `EventWriter::append_raw_line` for single-pass serialization when streaming events to both log and stdout.
- `cli::health` module and typed `cli::ExitCode` enum.
- `rust-toolchain.toml` (stable channel with `rustfmt` and `clippy`), `clippy.toml`, and strict `[lints.rust]` / `[lints.clippy]` policy in `Cargo.toml`.
- Crate-level and public API documentation with runnable doc-tests.

### Changed

- **Timestamps**: Replaced unmaintained `chrono` (`RUSTSEC-2026-0543`) with `jiff` (`acp_lite::event::Timestamp`); JSON RFC 3339 wire format is unchanged.
- **Error handling**: Library APIs now return `acp_lite::Result<T>` instead of `anyhow::Result<T>`; `anyhow` is used only at the `acp-lite` binary entrypoint.
- **Engine & Driver APIs**:
  - `Engine::run` now returns `Result<RunHandle>` instead of `Result<(Option<u32>, EventStream)>`.
  - `RunConfig::timeout` is now a `std::time::Duration` (replacing `timeout_secs: u64`).
  - `EngineKind::from_str` now rejects empty/whitespace-only names (`Error::InvalidEngineName`), adds `EngineKind::custom` and `EngineKind::as_str`, and serializes custom variants as plain strings.
  - `Permission` and `SessionState` now implement `FromStr`, `Display`, and `as_str()`.
  - `AcpEvent::TurnStarted.engine` is now `EngineKind`, and `AcpEvent::ts()` returns `Timestamp` by value.
- **Session APIs**:
  - `SessionRecord::id`, `engine`, and `cwd` are now typed as `SessionId`, `EngineKind`, and `PathBuf` (JSON schema unchanged).
  - `SessionRepository::load`, `exists`, and `delete` now take `&SessionId`; `list` takes `Option<&EngineKind>`; `cleanup` takes `std::time::Duration` (replacing `ttl_hours: u64`).
  - `EventWriter::append` now takes `&mut self` and reuses an open file descriptor and byte buffer across writes.
- **Normalizer APIs**:
  - `Normalizer::normalize` is now infallible (`fn normalize(&self, raw_line: &str) -> Option<AcpEvent>`).
  - Codex, Gemini, and Claude normalizers now deserialize lines via typed borrowed serde structs instead of `serde_json::Value`.
- **CLI module APIs**:
  - Moved `OutputFormat` to `acp_lite::cli::OutputFormat` (re-exported from `acp_lite::cli::run`).
  - `cli::status::execute` and `cli::list::execute` are now synchronous functions taking `&StatusArgs` / `&ListArgs` and returning `Result<ExitCode>`.
  - `cli::run::execute`, `cli::cancel::execute`, and `cli::health::execute` now return `Result<ExitCode>`.
  - Invalid `--permission` / `--status` CLI flags now fail during argument parsing with exit code `2` (matching documented CLI usage error code).
- **API extensibility**: Marked public extensible enums and structs `#[non_exhaustive]` (`Error`, `EngineKind`, `Permission`, `RunConfig`, `RunHandle`, `AcpEvent`, `StreamKind`, `ErrorCode`, `AnyDriver`, `AnyNormalizer`, `SessionState`).
- **Dependencies**: Narrowed `tokio` features from `"full"` to `["io-util", "macros", "process", "rt", "sync", "time"]` and removed the `RUSTSEC-2026-0543` ignore from `deny.toml`.

### Fixed

- `RawCliDriver` now bounds stderr capture to 64 KiB while continuing to drain the pipe so noisy children cannot OOM or deadlock.
- `RawCliDriver` now enforces the configured timeout across both stdout reading and `child.wait()`, terminates child process groups when the event stream is dropped early, and applies a 10-second timeout to `health()`.
- `SessionRepository::save` removes stale `.json.tmp` files if writing or renaming fails, and `SessionRepository::load` distinguishes `Error::SessionNotFound` from corrupted JSON or I/O errors.
- `acp-lite cancel` now polls briefly for process-group exit instead of always sleeping the full 500 ms after `SIGTERM`.

## [2.0.0] - 2026-03-11

Initial public Rust crate and CLI release (rewritten from the v1 shell script).

### Added

- Unified `Engine` trait and `RawCliDriver` supporting `codex`, `gemini`, `claude`, and custom commands.
- Normalized `AcpEvent` JSON/JSONL event stream (`turn_started`, `text_delta`, `tool_call`, `turn_completed`, `status`, `error`) with token usage tracking.
- Local session storage (`SessionRepository` and append-only `EventWriter`) under `$XDG_DATA_HOME/acp-lite/sessions/` or `~/.local/share/acp-lite/sessions/`.
- CLI subcommands: `run`, `status`, `cancel`, `list`, and `health`, with agent-friendly `stdout`/`stderr` separation.
- Unix process-group isolation (`process_group(0)`) so `cancel` and timeouts terminate child process trees cleanly.
- Library crate (`acp_lite`) for embedding directly in Rust applications.
