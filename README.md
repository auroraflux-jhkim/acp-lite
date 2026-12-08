# acp-lite

One command to run different AI coding CLIs (Codex, Gemini, Claude Code, or a custom command) and receive the same normalized event stream. Works both as a CLI binary and as a Rust library crate.

## Why

When one agent delegates work to another, every CLI emits a different output format. `acp-lite` hides those differences behind an `Engine` trait: each driver launches the underlying tool, and a normalizer converts its output into a common `AcpEvent` stream (`turn_started`, `text_delta`, `tool_call`, `turn_completed`, `status`, `error`). Sessions are persisted locally so runs can be listed, inspected, or cancelled.

## Features

- Drivers for `codex`, `gemini`, `claude`, and custom commands behind one `Engine` trait
- Normalized event stream (`AcpEvent`), including token usage (`input_tokens`, `output_tokens`, `cached_tokens`)
- Typed library errors (`acp_lite::Error` via `thiserror`), validated `SessionId`s, and RFC 3339 UTC timestamps (`jiff::Timestamp`)
- Session metadata (`<id>.json`) and append-only event logs (`<id>.jsonl`) stored under `$XDG_DATA_HOME/acp-lite/sessions/` or `~/.local/share/acp-lite/sessions/`
- `run`, `status`, `cancel`, `list`, and `health` subcommands
- Agent-friendly `stdout` / `stderr` separation (structured JSON/JSONL on `stdout`, diagnostics on `stderr`)
- Sets `ACP_LITE=1` in child process environments so delegated tools can detect nested invocation
- Usable as a Rust library (`acp_lite`) from other programs

## Status

`acp-lite` is usable today for CLI orchestration and library embedding, with a few experimental or partial areas:

- **Driver backend**: All built-in engines currently use `RawCliDriver` (subprocess + JSONL normalization). A native ACP SDK driver is planned future work.
- **Claude driver**: Basic/experimental — normalizes `system` (`init`), `assistant`, and `result` JSON lines.
- **Permissions**: `--permission` (`approve-reads`, `approve-all`, `deny-all`) currently maps flags only for `codex` (`approve-all` passes `--dangerously-bypass-approvals-and-sandbox`; `deny-all` passes `-s read-only`). `gemini` runs with `-y`, and `claude`/custom commands ignore `--permission`.
- **Custom engines**: Invoked as `<command> -p <prompt>` (with `-m <model>` when `--model` is set) and normalized line-by-line as `text_delta` events.
- **Cancellation**: On Unix, child processes start in their own process group (`process_group(0)`), so `cancel`, timeouts, and early stream drops send `SIGTERM` then `SIGKILL` to the entire child process tree. On non-Unix platforms `cancel` only updates the session state.

## Installation

Requires Rust 1.89 or later (2024 edition; `rust-toolchain.toml` pins the stable channel with `rustfmt` and `clippy`). Build and install from source:

```bash
cargo install --path .
```

The underlying CLIs (`codex`, `gemini`, `claude`) must be installed, available on `PATH`, and authenticated separately. Check availability with:

```bash
acp-lite health
```

## Usage

### `run`

Run a prompt on an AI engine:

```bash
acp-lite run [OPTIONS] <ENGINE> <PROMPT>
```

| Option | Default | Description |
|--------|---------|-------------|
| `--cwd <CWD>` | `.` | Working directory for the child process |
| `--timeout <TIMEOUT>` | `600` | Timeout in seconds |
| `--stream` | `false` | Stream normalized `AcpEvent` objects as JSONL to `stdout` |
| `--format <FORMAT>` | `json` | Non-streaming output format (`json`, `text`) |
| `--model <MODEL>` | *(none)* | Model override passed to the engine |
| `--permission <PERMISSION>` | `approve-reads` | Permission mode (`approve-reads`, `approve-all`, `deny-all`) |

Examples:

```bash
acp-lite run codex "Summarize the failing tests in this repo"
acp-lite run gemini "Review src/engine.rs for error handling gaps" --format text
acp-lite run codex "List Cargo dependencies" --cwd /path/to/repo --timeout 120 --stream
```

### `status`

Show metadata for one session, or all sessions when `SESSION_ID` is omitted:

```bash
acp-lite status [SESSION_ID] [--format json|text]
```

- `--format <FORMAT>` defaults to `json` (`json`, `text`).

### `list`

List recorded sessions, optionally filtered by engine or status:

```bash
acp-lite list [--engine <ENGINE>] [--status <STATUS>] [--format json|text]
```

- `--status <STATUS>` accepts `running`, `completed`, `failed`, or `cancelled`.
- `--format <FORMAT>` defaults to `json` (`json`, `text`).

### `cancel`

Cancel a running session (on Unix, sends `SIGTERM` followed by `SIGKILL` to the child's process group):

```bash
acp-lite cancel <SESSION_ID>
```

### `health`

Verify that one engine (or all built-in engines: `codex`, `gemini`, `claude`) is installed and responds to `--version`:

```bash
acp-lite health [ENGINE]
```

### Exit Codes

| Code | Meaning |
|------|---------|
| `0` | Success |
| `1` | General error (spawn failure, non-zero engine exit, or health check failure) |
| `2` | CLI usage error |
| `3` | Execution timed out |
| `4` | Working directory or session not found |

## Library Usage

```rust
use std::time::Duration;

use acp_lite::driver::AnyDriver;
use acp_lite::engine::{Engine, EngineKind, RunConfig};
use tokio_stream::StreamExt;

#[tokio::main(flavor = "current_thread")]
async fn main() -> acp_lite::Result<()> {
    let driver = AnyDriver::for_kind(EngineKind::Codex);
    let config = RunConfig::default().with_timeout(Duration::from_secs(120));

    let mut handle = driver.run("Summarize this repository", &config).await?;
    while let Some(event) = handle.events.next().await {
        println!("{}", serde_json::to_string(&event)?);
    }

    Ok(())
}
```

## Design Docs

- [ADR: ACP-Lite v2](docs/adr/2026-03-11-acp-lite-v2.md) — rationale for rewriting the v1 shell script as a Rust crate and CLI
- [Spec: ACP-Lite v2](docs/specs/2026-03-11-acp-lite-v2-spec.md) — architecture, event schema, and storage design

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo deny check
cargo audit
```

## Trademarks

`acp-lite` is an independent open-source project and is not affiliated with, sponsored by, or endorsed by OpenAI, Google, Anthropic, or the maintainers of any third-party CLI tools it invokes. Codex, Gemini, and Claude / Claude Code are trademarks of their respective owners.

## License

MIT — see [LICENSE](LICENSE).
