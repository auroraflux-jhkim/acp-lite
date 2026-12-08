use crate::event::{AcpEvent, ErrorCode, StreamKind, TokenUsage};
use crate::normalizer::Normalizer;
use anyhow::Result;
use chrono::Utc;
use serde_json::Value;

pub struct CodexNormalizer;

impl Normalizer for CodexNormalizer {
    fn normalize(&self, raw_line: &str) -> Result<Option<AcpEvent>> {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }

        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            return Ok(Some(status_from(trimmed)));
        };

        let event_type = v.get("type").and_then(Value::as_str).unwrap_or("");

        match event_type {
            "thread.started" => {
                let session_id = v
                    .get("thread_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Ok(Some(AcpEvent::TurnStarted {
                    engine: "codex".to_string(),
                    session_id,
                    ts: Utc::now(),
                }))
            }
            "turn.started" => Ok(None),
            "item.completed" => Ok(Some(normalize_item_completed(&v))),
            "item.started" => Ok(normalize_item_started(&v)),
            "turn.completed" => {
                let usage = extract_codex_usage(&v);
                Ok(Some(AcpEvent::TurnCompleted {
                    usage,
                    duration_ms: None,
                    ts: Utc::now(),
                }))
            }
            _ => Ok(Some(status_from(trimmed))),
        }
    }
}

fn normalize_item_completed(v: &Value) -> AcpEvent {
    let item = v.get("item").unwrap_or(&Value::Null);
    let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");

    match item_type {
        "reasoning" => {
            let text = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            AcpEvent::TextDelta {
                text,
                stream: StreamKind::Reasoning,
                ts: Utc::now(),
            }
        }
        "agent_message" => {
            let text = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            AcpEvent::TextDelta {
                text,
                stream: StreamKind::Output,
                ts: Utc::now(),
            }
        }
        "command_execution" => {
            let name = item
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let status = item
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let exit_code = item
                .get("exit_code")
                .and_then(Value::as_i64)
                .map(|c| c as i32);
            let output = item
                .get("aggregated_output")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            AcpEvent::ToolCall {
                name,
                status,
                exit_code,
                output,
                ts: Utc::now(),
            }
        }
        "error" => {
            let message = item
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            AcpEvent::Error {
                code: ErrorCode::AgentError,
                message,
                ts: Utc::now(),
            }
        }
        _ => status_from(&v.to_string()),
    }
}

fn normalize_item_started(v: &Value) -> Option<AcpEvent> {
    let item = v.get("item")?;
    let item_type = item.get("type").and_then(Value::as_str)?;
    if item_type != "command_execution" {
        return None;
    }
    let name = item
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Some(AcpEvent::ToolCall {
        name,
        status: "in_progress".to_string(),
        exit_code: None,
        output: String::new(),
        ts: Utc::now(),
    })
}

fn extract_codex_usage(v: &Value) -> TokenUsage {
    let usage = v.get("usage").unwrap_or(&Value::Null);
    TokenUsage {
        input_tokens: usage
            .get("input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        output_tokens: usage
            .get("output_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        cached_tokens: usage
            .get("cached_input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    }
}

fn status_from(raw: &str) -> AcpEvent {
    AcpEvent::Status {
        text: raw.chars().take(200).collect(),
        ts: Utc::now(),
    }
}
