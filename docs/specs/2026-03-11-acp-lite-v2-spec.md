# Spec: ACP-Lite v2 — Rust Crate + CLI

> Status: Implemented (v2.0.0; originally drafted 2026-03-11)
> ADR: `docs/adr/2026-03-11-acp-lite-v2.md`

## 1. Vision, Goals, and Background

### Vision
"One interface regardless of which AI CLI is invoked—swap the driver to swap the engine."

### Goals
1. Replace the v1 zsh script with a Rust library crate and CLI binary
2. Enable direct crate embedding in Rust host applications and daemons
3. Support CLI invocation from agent workflows (`acp-lite run <engine> <prompt>`)
4. Completely remove the Python normalizer runtime dependency
5. Provide an extensible driver architecture where new engines can be added modularly

### Background
v1 consisted of a 528-line zsh script plus an inline Python normalizer. Its limitations included:
- Not directly callable as a library from Rust applications
- Runtime dependency on Python for output normalization
- Adding a new engine required expanding shell `case` branches
- No static type safety

## 2. Architecture

### Crate Layout

```
acp-lite/
  src/
    lib.rs              # Public API exports
    engine.rs           # Engine trait + EngineKind enum
    event.rs            # AcpEvent enum (unified event schema)
    session/
      mod.rs
      record.rs         # SessionRecord (serde)
      repository.rs     # Session CRUD + TTL cleanup
      event_writer.rs   # Append-only JSONL event writer
    driver/
      mod.rs            # AnyDriver enum dispatch
      raw_cli.rs        # RawCliDriver: tokio::process + JSONL parsing
    normalizer/
      mod.rs            # Normalizer trait + PassthroughNormalizer
      codex.rs          # Codex JSONL -> AcpEvent
      gemini.rs         # Gemini JSONL -> AcpEvent
      claude.rs         # Claude JSONL -> AcpEvent
    cli/
      mod.rs
      run.rs            # run subcommand
      status.rs         # status subcommand
      cancel.rs         # cancel subcommand
      list.rs           # list subcommand
  src/bin/
    acp-lite.rs         # CLI entrypoint (clap)
```

### Driver Abstraction

```
Engine trait
  ├─ RawCliDriver (codex, gemini, claude, custom)
  │   └─ tokio::process::Command -> stdout JSONL -> Normalizer -> AcpEvent
  └─ (Future) AcpDriver (agent-client-protocol SDK)
```

### SessionRecord Lifecycle

```
run command -> SessionRecord::new(Running)
  -> spawn CLI -> EventWriter.append(events)
  -> complete/fail/cancel -> SessionRecord.save()
  -> ~/.local/share/acp-lite/sessions/{id}.json + {id}.jsonl
```

## 3. Detailed Design

### CLI Interface

```
acp-lite run <engine> <prompt> [--cwd DIR] [--timeout SECS] [--stream] [--format json|text] [--model MODEL] [--permission MODE]
acp-lite status [session_id] [--format json|text]
acp-lite cancel <session_id>
acp-lite list [--engine ENGINE] [--status running|completed|failed|cancelled] [--format json|text]
acp-lite health [engine]
```

### Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | General error (spawn failure, child error, health check failure) |
| 2 | CLI usage error |
| 3 | Timeout |
| 4 | Session or working directory not found |
| 5 | Permission denied (reserved) |
| 130 | Interrupted (Ctrl+C) |

### AcpEvent Schema (Unified Events)

| Event | Fields |
|-------|--------|
| `turn_started` | `engine`, `session_id`, `ts` |
| `text_delta` | `text`, `stream` (`output` / `reasoning`), `ts` |
| `tool_call` | `name`, `status`, `exit_code`, `output`, `ts` |
| `turn_completed` | `usage` (`input_tokens`, `output_tokens`, `cached_tokens`), `duration_ms`, `ts` |
| `status` | `text`, `ts` |
| `error` | `code`, `message`, `ts` |

### Storage

Default location: `$XDG_DATA_HOME/acp-lite/sessions/` or `~/.local/share/acp-lite/sessions/` (falls back to `<temp_dir>/acp-lite/sessions/` if neither is set).
- `{id}.json` — `SessionRecord` metadata (atomic write: `.json.tmp` -> rename)
- `{id}.jsonl` — event log (append-only)
- TTL cleanup: `SessionRepository::cleanup(ttl_hours)` removes non-running sessions older than the cutoff (e.g., 72 hours)

### stdout / stderr Separation

- `stdout`: structured data (JSON/JSONL or formatted text output)
- `stderr`: diagnostics (errors, status warnings)

AI agents piping `stdout` receive valid JSON/JSONL without diagnostic noise.

## 4. Implementation Plan

| Phase | Scope | Parallelism |
|-------|-------|-------------|
| P1 | `AcpEvent` types + normalizers (`codex`, `gemini`, `claude`) | — |
| P2 | `Engine` trait + `RawCliDriver` | Parallel with P1 |
| P3 | `SessionRecord` + `SessionRepository` + `EventWriter` | Parallel with P1 |
| P4 | CLI binary (`clap`) | After P1–P3 |
| P5 | Tests + build verification | After P4 |
| P6 | Downstream CLI/skill migration + v1 retirement | After P5 |
| P7 | Embedded Rust library integration | After P5 |

## 5. Definition of Done

- [x] `acp-lite run gemini "..."` -> stdout JSON, exit 0
- [x] `acp-lite run codex "..."` -> stdout JSON, exit 0
- [x] Codex and Gemini normalizer unit tests pass
- [x] `SessionRecord` CRUD + atomic write + TTL cleanup
- [x] `status`, `cancel`, `list`, and `health` subcommands implemented
- [x] `--stream` mode emits JSONL event stream
- [x] Process cancellation sends `SIGTERM`, waits briefly, then `SIGKILL` (Unix)
- [x] Timeout exits with code 3 and emits timeout error event
- [x] `--format text` outputs human-readable text
- [x] Agent-friendly separation of `stdout` data and `stderr` diagnostics
