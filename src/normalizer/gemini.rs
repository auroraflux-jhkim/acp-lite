//! Normalizer for Google Gemini CLI (`gemini -o stream-json`) output.

use serde::Deserialize;

use crate::engine::EngineKind;
use crate::event::{AcpEvent, StreamKind, Timestamp, TokenUsage};
use crate::normalizer::{BorrowedStr, Normalizer, status_event};

/// Normalizes JSONL output emitted by `gemini -o stream-json`.
#[derive(Debug, Clone, Copy, Default)]
pub struct GeminiNormalizer;

#[derive(Deserialize)]
struct GeminiLine<'a> {
    #[serde(default, borrow, rename = "type")]
    event_type: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    session_id: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    role: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    content: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    name: Option<BorrowedStr<'a>>,
    #[serde(default, borrow)]
    status: Option<BorrowedStr<'a>>,
    #[serde(default)]
    exit_code: Option<i64>,
    #[serde(default, borrow)]
    output: Option<BorrowedStr<'a>>,
    #[serde(default)]
    usage: Option<GeminiUsage>,
    #[serde(default, rename = "inputTokens")]
    input_tokens: u64,
    #[serde(default, rename = "outputTokens")]
    output_tokens: u64,
    #[serde(default, rename = "cachedTokens")]
    cached_tokens: u64,
}

#[derive(Deserialize)]
struct GeminiUsage {
    #[serde(default, rename = "inputTokens")]
    input: u64,
    #[serde(default, rename = "outputTokens")]
    output: u64,
    #[serde(default, rename = "cachedTokens")]
    cached: u64,
}

impl Normalizer for GeminiNormalizer {
    fn normalize(&self, raw_line: &str) -> Option<AcpEvent> {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let Ok(line) = serde_json::from_str::<GeminiLine<'_>>(trimmed) else {
            return Some(status_event(trimmed));
        };

        let event_type = line.event_type.as_ref().map_or("", BorrowedStr::as_str);

        match event_type {
            "init" => Some(AcpEvent::TurnStarted {
                engine: EngineKind::Gemini,
                session_id: line
                    .session_id
                    .map_or_else(String::new, BorrowedStr::into_owned),
                ts: Timestamp::now(),
            }),
            "message" => {
                let role = line.role.as_ref().map_or("", BorrowedStr::as_str);
                if role != "assistant" {
                    return Some(status_event(trimmed));
                }
                Some(AcpEvent::TextDelta {
                    text: line
                        .content
                        .map_or_else(String::new, BorrowedStr::into_owned),
                    stream: StreamKind::Output,
                    ts: Timestamp::now(),
                })
            }
            "result" => {
                let usage = match line.usage {
                    Some(u) => TokenUsage {
                        input_tokens: u.input,
                        output_tokens: u.output,
                        cached_tokens: u.cached,
                    },
                    None => TokenUsage {
                        input_tokens: line.input_tokens,
                        output_tokens: line.output_tokens,
                        cached_tokens: line.cached_tokens,
                    },
                };
                Some(AcpEvent::TurnCompleted {
                    usage,
                    duration_ms: None,
                    ts: Timestamp::now(),
                })
            }
            "tool_use" => Some(AcpEvent::ToolCall {
                name: line.name.map_or_else(String::new, BorrowedStr::into_owned),
                status: line
                    .status
                    .map_or_else(String::new, BorrowedStr::into_owned),
                exit_code: line.exit_code.and_then(|c| i32::try_from(c).ok()),
                output: line
                    .output
                    .map_or_else(String::new, BorrowedStr::into_owned),
                ts: Timestamp::now(),
            }),
            _ => Some(status_event(trimmed)),
        }
    }
}
