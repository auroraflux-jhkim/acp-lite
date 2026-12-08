use crate::event::{AcpEvent, ErrorCode, StreamKind, TokenUsage};
use crate::normalizer::Normalizer;
use anyhow::Result;
use chrono::Utc;

pub struct ClaudeNormalizer;

impl Normalizer for ClaudeNormalizer {
    fn normalize(&self, raw_line: &str) -> Result<Option<AcpEvent>> {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }

        let v: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => {
                return Ok(Some(AcpEvent::Status {
                    text: trimmed.chars().take(200).collect(),
                    ts: Utc::now(),
                }));
            }
        };

        let event_type = v.get("type").and_then(|t| t.as_str()).unwrap_or("");

        match event_type {
            "system" => {
                let subtype = v.get("subtype").and_then(|s| s.as_str()).unwrap_or("");
                if subtype == "init" {
                    let session_id = v
                        .get("session_id")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_string();
                    Ok(Some(AcpEvent::TurnStarted {
                        engine: "claude".to_string(),
                        session_id,
                        ts: Utc::now(),
                    }))
                } else {
                    Ok(None)
                }
            }
            "assistant" => {
                // Extract text from message.content array
                let content = v.pointer("/message/content");
                let mut text = String::new();
                if let Some(serde_json::Value::Array(items)) = content {
                    for item in items {
                        if item.get("type").and_then(|t| t.as_str()) == Some("text")
                            && let Some(t) = item.get("text").and_then(|t| t.as_str())
                        {
                            text.push_str(t);
                        }
                    }
                }
                if text.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(AcpEvent::TextDelta {
                        text,
                        stream: StreamKind::Output,
                        ts: Utc::now(),
                    }))
                }
            }
            "result" => {
                let subtype = v.get("subtype").and_then(|s| s.as_str()).unwrap_or("");
                if subtype == "error" {
                    let message = v
                        .get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("unknown error")
                        .to_string();
                    Ok(Some(AcpEvent::Error {
                        code: ErrorCode::AgentError,
                        message,
                        ts: Utc::now(),
                    }))
                } else {
                    let input_tokens = v.get("input_tokens").and_then(|n| n.as_u64()).unwrap_or(0);
                    let output_tokens =
                        v.get("output_tokens").and_then(|n| n.as_u64()).unwrap_or(0);
                    let duration_ms = v.get("duration_ms").and_then(|n| n.as_u64());
                    Ok(Some(AcpEvent::TurnCompleted {
                        usage: TokenUsage {
                            input_tokens,
                            output_tokens,
                            cached_tokens: 0,
                        },
                        duration_ms,
                        ts: Utc::now(),
                    }))
                }
            }
            _ => Ok(None),
        }
    }
}
