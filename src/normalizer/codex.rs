//! Normalizer for `OpenAI` Codex CLI (`codex exec --json`) output.

use serde::Deserialize;

use crate::engine::EngineKind;
use crate::event::{AcpEvent, ErrorCode, StreamKind, Timestamp, TokenUsage};
use crate::normalizer::{BorrowedStr, Normalizer, status_event};

/// Normalizes JSONL output emitted by `codex exec --json`.
///
/// # Examples
///
/// ```
/// use acp_lite::engine::EngineKind;
/// use acp_lite::event::AcpEvent;
/// use acp_lite::normalizer::Normalizer;
/// use acp_lite::normalizer::codex::CodexNormalizer;
///
/// let line = r#"{"type":"thread.started","thread_id":"tid-1"}"#;
/// let event = CodexNormalizer.normalize(line).unwrap();
/// assert!(matches!(
///     event,
///     AcpEvent::TurnStarted { engine: EngineKind::Codex, ref session_id, .. } if session_id == "tid-1"
/// ));
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct CodexNormalizer;

#[derive(Deserialize)]
struct CodexLine<'a> {
    #[serde(default, borrow, rename = "type")]
    event_type: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    thread_id: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    item: Option<CodexItem<'a>>,
    #[serde(default)]
    usage: Option<CodexUsage>,
}

#[derive(Deserialize)]
struct CodexItem<'a> {
    #[serde(default, borrow, rename = "type")]
    item_type: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    text: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    command: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    status: Option<BorrowedStr<'a>>,
    #[serde(default)]
    exit_code: Option<i64>,
    #[serde(default, borrow)]
    aggregated_output: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    message: Option<BorrowedStr<'a>>,
}

#[derive(Deserialize, Default)]
struct CodexUsage {
    #[serde(default, rename = "input_tokens")]
    input: u64,
    #[serde(default, rename = "output_tokens")]
    output: u64,
    #[serde(default, rename = "cached_input_tokens")]
    cached: u64,
}

impl Normalizer for CodexNormalizer {
    fn normalize(&self, raw_line: &str) -> Option<AcpEvent> {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let Ok(line) = serde_json::from_str::<CodexLine<'_>>(trimmed) else {
            return Some(status_event(trimmed));
        };

        let event_type = line.event_type.as_ref().map_or("", BorrowedStr::as_str);

        match event_type {
            "thread.started" => Some(AcpEvent::TurnStarted {
                engine: EngineKind::Codex,
                session_id: line
                    .thread_id
                    .map_or_else(String::new, BorrowedStr::into_owned),
                ts: Timestamp::now(),
            }),
            "turn.started" => None,
            "item.completed" => Some(normalize_item_completed(line.item, trimmed)),
            "item.started" => normalize_item_started(line.item),
            "turn.completed" => {
                let usage = line.usage.unwrap_or_default();
                Some(AcpEvent::TurnCompleted {
                    usage: TokenUsage {
                        input_tokens: usage.input,
                        output_tokens: usage.output,
                        cached_tokens: usage.cached,
                    },
                    duration_ms: None,
                    ts: Timestamp::now(),
                })
            }
            _ => Some(status_event(trimmed)),
        }
    }
}

fn normalize_item_completed(item: Option<CodexItem<'_>>, raw_trimmed: &str) -> AcpEvent {
    let Some(item) = item else {
        return status_event(raw_trimmed);
    };
    let item_type = item.item_type.as_ref().map_or("", BorrowedStr::as_str);

    match item_type {
        "reasoning" => AcpEvent::TextDelta {
            text: item.text.map_or_else(String::new, BorrowedStr::into_owned),
            stream: StreamKind::Reasoning,
            ts: Timestamp::now(),
        },
        "agent_message" => AcpEvent::TextDelta {
            text: item.text.map_or_else(String::new, BorrowedStr::into_owned),
            stream: StreamKind::Output,
            ts: Timestamp::now(),
        },
        "command_execution" => AcpEvent::ToolCall {
            name: item
                .command
                .map_or_else(String::new, BorrowedStr::into_owned),
            status: item
                .status
                .map_or_else(String::new, BorrowedStr::into_owned),
            exit_code: item.exit_code.and_then(|c| i32::try_from(c).ok()),
            output: item
                .aggregated_output
                .map_or_else(String::new, BorrowedStr::into_owned),
            ts: Timestamp::now(),
        },
        "error" => AcpEvent::Error {
            code: ErrorCode::AgentError,
            message: item
                .message
                .map_or_else(String::new, BorrowedStr::into_owned),
            ts: Timestamp::now(),
        },
        _ => status_event(raw_trimmed),
    }
}

fn normalize_item_started(item: Option<CodexItem<'_>>) -> Option<AcpEvent> {
    let item = item?;
    if item.item_type.as_ref().map(BorrowedStr::as_str) != Some("command_execution") {
        return None;
    }
    Some(AcpEvent::ToolCall {
        name: item
            .command
            .map_or_else(String::new, BorrowedStr::into_owned),
        status: "in_progress".to_owned(),
        exit_code: None,
        output: String::new(),
        ts: Timestamp::now(),
    })
}
