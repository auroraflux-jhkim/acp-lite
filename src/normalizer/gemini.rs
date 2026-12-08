use crate::event::{AcpEvent, StreamKind, TokenUsage};
use crate::normalizer::Normalizer;
use anyhow::Result;
use chrono::Utc;
use serde_json::Value;

pub struct GeminiNormalizer;

impl Normalizer for GeminiNormalizer {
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
            "init" => {
                let session_id = v
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Ok(Some(AcpEvent::TurnStarted {
                    engine: "gemini".to_string(),
                    session_id,
                    ts: Utc::now(),
                }))
            }
            "message" => {
                let role = v.get("role").and_then(Value::as_str).unwrap_or("");
                if role != "assistant" {
                    return Ok(Some(status_from(trimmed)));
                }
                let text = v
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Ok(Some(AcpEvent::TextDelta {
                    text,
                    stream: StreamKind::Output,
                    ts: Utc::now(),
                }))
            }
            "result" => {
                let usage = extract_gemini_usage(&v);
                Ok(Some(AcpEvent::TurnCompleted {
                    usage,
                    duration_ms: None,
                    ts: Utc::now(),
                }))
            }
            "tool_use" => {
                let name = v
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let status = v
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let exit_code = v.get("exit_code").and_then(Value::as_i64).map(|c| c as i32);
                let output = v
                    .get("output")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Ok(Some(AcpEvent::ToolCall {
                    name,
                    status,
                    exit_code,
                    output,
                    ts: Utc::now(),
                }))
            }
            _ => Ok(Some(status_from(trimmed))),
        }
    }
}

fn extract_gemini_usage(v: &Value) -> TokenUsage {
    let usage = v.get("usage").unwrap_or(v);
    TokenUsage {
        input_tokens: usage
            .get("inputTokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        output_tokens: usage
            .get("outputTokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        cached_tokens: usage
            .get("cachedTokens")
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
