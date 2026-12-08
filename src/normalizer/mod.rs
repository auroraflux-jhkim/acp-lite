//! Line-by-line output normalizers translating engine-specific JSONL into [`AcpEvent`].

pub mod claude;
pub mod codex;
pub mod gemini;

use std::borrow::Cow;

use serde::Deserialize;

use crate::engine::EngineKind;
use crate::event::{AcpEvent, StreamKind, Timestamp};

/// Maximum number of Unicode scalar values retained in fallback [`AcpEvent::Status`] lines.
pub const MAX_STATUS_CHARS: usize = 200;

/// Converts a single raw stdout line from an AI CLI into an optional [`AcpEvent`].
///
/// Implementations are best-effort and infallible: unrecognized or malformed
/// lines either return `None` or a truncated [`AcpEvent::Status`] event.
pub trait Normalizer: Send + Sync {
    /// Normalizes a single line of engine output.
    fn normalize(&self, raw_line: &str) -> Option<AcpEvent>;
}

/// Static-dispatch wrapper over the built-in normalizers.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum AnyNormalizer {
    /// Normalizer for `codex exec --json`.
    Codex(codex::CodexNormalizer),
    /// Normalizer for `gemini -o stream-json`.
    Gemini(gemini::GeminiNormalizer),
    /// Normalizer for `claude --output-format stream-json`.
    Claude(claude::ClaudeNormalizer),
    /// Line-by-line passthrough for custom commands.
    Passthrough(PassthroughNormalizer),
}

impl AnyNormalizer {
    /// Selects the appropriate normalizer for `kind`.
    #[must_use]
    pub const fn for_kind(kind: &EngineKind) -> Self {
        match kind {
            EngineKind::Codex => Self::Codex(codex::CodexNormalizer),
            EngineKind::Gemini => Self::Gemini(gemini::GeminiNormalizer),
            EngineKind::Claude => Self::Claude(claude::ClaudeNormalizer),
            EngineKind::Custom(_) => Self::Passthrough(PassthroughNormalizer),
        }
    }
}

impl Normalizer for AnyNormalizer {
    fn normalize(&self, raw_line: &str) -> Option<AcpEvent> {
        match self {
            Self::Codex(n) => n.normalize(raw_line),
            Self::Gemini(n) => n.normalize(raw_line),
            Self::Claude(n) => n.normalize(raw_line),
            Self::Passthrough(n) => n.normalize(raw_line),
        }
    }
}

/// Passthrough normalizer for custom engine commands.
///
/// Emits every non-empty line as a [`AcpEvent::TextDelta`] on [`StreamKind::Output`].
///
/// # Examples
///
/// ```
/// use acp_lite::event::{AcpEvent, StreamKind};
/// use acp_lite::normalizer::{Normalizer, PassthroughNormalizer};
///
/// let n = PassthroughNormalizer;
/// assert!(n.normalize("   ").is_none());
/// match n.normalize("hello") {
///     Some(AcpEvent::TextDelta { text, stream: StreamKind::Output, .. }) => {
///         assert_eq!(text, "hello\n");
///     }
///     other => panic!("unexpected event: {other:?}"),
/// }
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct PassthroughNormalizer;

impl Normalizer for PassthroughNormalizer {
    fn normalize(&self, raw_line: &str) -> Option<AcpEvent> {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut text = String::with_capacity(trimmed.len() + 1);
        text.push_str(trimmed);
        text.push('\n');
        Some(AcpEvent::TextDelta {
            text,
            stream: StreamKind::Output,
            ts: Timestamp::now(),
        })
    }
}

/// Wrapper that preserves zero-copy borrowing for unescaped JSON strings even
/// when wrapped in `Option<BorrowedStr<'a>>`.
#[derive(Deserialize)]
#[serde(transparent)]
pub(crate) struct BorrowedStr<'a>(#[serde(borrow)] Cow<'a, str>);

impl BorrowedStr<'_> {
    pub(crate) fn as_str(&self) -> &str {
        self.0.as_ref()
    }

    pub(crate) fn into_owned(self) -> String {
        self.0.into_owned()
    }
}

/// Truncates `raw` to at most `max_chars` Unicode scalar values without allocating.
#[must_use]
pub(crate) fn truncate_chars(raw: &str, max_chars: usize) -> &str {
    match raw.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => &raw[..byte_idx],
        None => raw,
    }
}

/// Builds a bounded [`AcpEvent::Status`] event from raw text.
#[must_use]
pub(crate) fn status_event(raw: &str) -> AcpEvent {
    AcpEvent::Status {
        text: truncate_chars(raw, MAX_STATUS_CHARS).to_owned(),
        ts: Timestamp::now(),
    }
}
