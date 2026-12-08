pub mod claude;
pub mod codex;
pub mod gemini;

use crate::event::AcpEvent;
use anyhow::Result;
use chrono::Utc;

pub trait Normalizer: Send + Sync {
    fn normalize(&self, raw_line: &str) -> Result<Option<AcpEvent>>;
}

/// Passthrough normalizer for unknown engine formats.
/// Emits every non-empty line as TextDelta (best-effort text extraction).
pub struct PassthroughNormalizer;

impl Normalizer for PassthroughNormalizer {
    fn normalize(&self, raw_line: &str) -> Result<Option<AcpEvent>> {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        Ok(Some(AcpEvent::TextDelta {
            text: format!("{trimmed}\n"),
            stream: crate::event::StreamKind::Output,
            ts: Utc::now(),
        }))
    }
}
