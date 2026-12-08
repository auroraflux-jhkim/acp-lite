# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [2.0.0] - 2026-03-11

Initial public Rust crate and CLI release (rewritten from the v1 shell script).

### Added

- Unified `Engine` trait and `RawCliDriver` supporting `codex`, `gemini`, `claude`, and custom commands.
- Normalized `AcpEvent` JSON/JSONL event stream (`turn_started`, `text_delta`, `tool_call`, `turn_completed`, `status`, `error`) with token usage tracking.
- Local session storage (`SessionRepository` and append-only `EventWriter`) under `$XDG_DATA_HOME/acp-lite/sessions/` or `~/.local/share/acp-lite/sessions/`.
- CLI subcommands: `run`, `status`, `cancel`, `list`, and `health`, with agent-friendly `stdout`/`stderr` separation.
- Unix process-group isolation (`process_group(0)`) so `cancel` and timeouts terminate child process trees cleanly.
- Library crate (`acp_lite`) for embedding directly in Rust applications.
