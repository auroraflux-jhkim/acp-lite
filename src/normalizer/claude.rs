//! Normalizer for Anthropic Claude Code CLI (`claude --output-format stream-json`) output.

use serde::Deserialize;

use crate::engine::EngineKind;
use crate::event::{AcpEvent, ErrorCode, StreamKind, Timestamp, TokenUsage};
use crate::normalizer::{BorrowedStr, Normalizer, status_event};

/// Normalizes JSONL output emitted by `claude --output-format stream-json`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClaudeNormalizer;

#[derive(Deserialize)]
struct ClaudeLine<'a> {
    #[serde(default, borrow, rename = "type")]
    event_type: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    subtype: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    session_id: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    message: Option<ClaudeMessage<'a>>,
    #[serde(default, borrow)]
    error: Option<BorrowedStr<'a>>,
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    duration_ms: Option<u64>,
}

#[derive(Deserialize)]
struct ClaudeMessage<'a> {
    #[serde(default, borrow)]
    content: Vec<ClaudeContentBlock<'a>>,
}

#[derive(Deserialize)]
struct ClaudeContentBlock<'a> {
    #[serde(default, borrow, rename = "type")]
    block_type: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    text: Option<BorrowedStr<'a>>,
}

impl Normalizer for ClaudeNormalizer {
    fn normalize(&self, raw_line: &str) -> Option<AcpEvent> {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let Ok(line) = serde_json::from_str::<ClaudeLine<'_>>(trimmed) else {
            return Some(status_event(trimmed));
        };

        let event_type = line.event_type.as_ref().map_or("", BorrowedStr::as_str);

        match event_type {
            "system" => {
                if line.subtype.as_ref().map(BorrowedStr::as_str) == Some("init") {
                    Some(AcpEvent::TurnStarted {
                        engine: EngineKind::Claude,
                        session_id: line
                            .session_id
                            .map_or_else(String::new, BorrowedStr::into_owned),
                        ts: Timestamp::now(),
                    })
                } else {
                    None
                }
            }
            "assistant" => {
                let message = line.message?;
                let total_len: usize = message
                    .content
                    .iter()
                    .filter(|item| {
                        item.block_type.as_ref().map(BorrowedStr::as_str) == Some("text")
                    })
                    .filter_map(|item| item.text.as_ref())
                    .map(|t| t.as_str().len())
                    .sum();
                if total_len == 0 {
                    return None;
                }
                let mut text = String::with_capacity(total_len);
                for item in message.content {
                    if item.block_type.as_ref().map(BorrowedStr::as_str) == Some("text")
                        && let Some(t) = item.text
                    {
                        text.push_str(t.as_str());
                    }
                }
                Some(AcpEvent::TextDelta {
                    text,
                    stream: StreamKind::Output,
                    ts: Timestamp::now(),
                })
            }
            "result" => {
                if line.subtype.as_ref().map(BorrowedStr::as_str) == Some("error") {
                    let message = line
                        .error
                        .map_or_else(|| "unknown error".to_owned(), BorrowedStr::into_owned);
                    Some(AcpEvent::Error {
                        code: ErrorCode::AgentError,
                        message,
                        ts: Timestamp::now(),
                    })
                } else {
                    Some(AcpEvent::TurnCompleted {
                        usage: TokenUsage {
                            input_tokens: line.input_tokens,
                            output_tokens: line.output_tokens,
                            cached_tokens: 0,
                        },
                        duration_ms: line.duration_ms,
                        ts: Timestamp::now(),
                    })
                }
            }
            _ => None,
        }
    }
}
