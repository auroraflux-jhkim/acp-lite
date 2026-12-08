use acp_lite::engine::EngineKind;
use acp_lite::event::{AcpEvent, ErrorCode, StreamKind, Timestamp, TokenUsage};
use acp_lite::normalizer::claude::ClaudeNormalizer;
use acp_lite::normalizer::codex::CodexNormalizer;
use acp_lite::normalizer::gemini::GeminiNormalizer;
use acp_lite::normalizer::{AnyNormalizer, Normalizer, PassthroughNormalizer};

// ── Codex tests ───────────────────────────────────────────────────────────────

#[test]
fn codex_thread_started() {
    let n = CodexNormalizer;
    let line = r#"{"type":"thread.started","thread_id":"tid-abc123"}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TurnStarted {
            engine, session_id, ..
        } => {
            assert_eq!(engine, EngineKind::Codex);
            assert_eq!(session_id, "tid-abc123");
        }
        other => panic!("expected TurnStarted, got {other:?}"),
    }
}

#[test]
fn codex_turn_started_returns_none() {
    let n = CodexNormalizer;
    let line = r#"{"type":"turn.started"}"#;
    assert!(n.normalize(line).is_none());
}

#[test]
fn codex_item_completed_reasoning() {
    let n = CodexNormalizer;
    let line = r#"{"type":"item.completed","item":{"type":"reasoning","text":"think step"}}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TextDelta { text, stream, .. } => {
            assert_eq!(text, "think step");
            assert_eq!(stream, StreamKind::Reasoning);
        }
        other => panic!("expected TextDelta(Reasoning), got {other:?}"),
    }
}

#[test]
fn codex_item_completed_agent_message() {
    let n = CodexNormalizer;
    let line = r#"{"type":"item.completed","item":{"type":"agent_message","text":"hello"}}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TextDelta { text, stream, .. } => {
            assert_eq!(text, "hello");
            assert_eq!(stream, StreamKind::Output);
        }
        other => panic!("expected TextDelta(Output), got {other:?}"),
    }
}

#[test]
fn codex_item_completed_command_execution_with_escapes() {
    let n = CodexNormalizer;
    let line = r#"{
        "type": "item.completed",
        "item": {
            "type": "command_execution",
            "command": "ls -la \"dir\"",
            "status": "success",
            "exit_code": 0,
            "aggregated_output": "file1\nfile2"
        }
    }"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::ToolCall {
            name,
            status,
            exit_code,
            output,
            ..
        } => {
            assert_eq!(name, "ls -la \"dir\"");
            assert_eq!(status, "success");
            assert_eq!(exit_code, Some(0));
            assert_eq!(output, "file1\nfile2");
        }
        other => panic!("expected ToolCall, got {other:?}"),
    }
}

#[test]
fn codex_item_completed_error() {
    let n = CodexNormalizer;
    let line = r#"{"type":"item.completed","item":{"type":"error","message":"something failed"}}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::Error { code, message, .. } => {
            assert_eq!(code, ErrorCode::AgentError);
            assert_eq!(message, "something failed");
        }
        other => panic!("expected Error, got {other:?}"),
    }
}

#[test]
fn codex_item_completed_unknown_item_falls_back_to_status() {
    let n = CodexNormalizer;
    let line = r#"{"type":"item.completed","item":{"type":"unknown_kind"}}"#;
    let event = n.normalize(line).unwrap();
    assert!(matches!(event, AcpEvent::Status { .. }));
}

#[test]
fn codex_item_started_command_execution() {
    let n = CodexNormalizer;
    let line =
        r#"{"type":"item.started","item":{"type":"command_execution","command":"cargo build"}}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::ToolCall {
            name,
            status,
            exit_code,
            ..
        } => {
            assert_eq!(name, "cargo build");
            assert_eq!(status, "in_progress");
            assert_eq!(exit_code, None);
        }
        other => panic!("expected ToolCall(in_progress), got {other:?}"),
    }
}

#[test]
fn codex_item_started_non_command_returns_none() {
    let n = CodexNormalizer;
    let line = r#"{"type":"item.started","item":{"type":"reasoning"}}"#;
    assert!(n.normalize(line).is_none());
}

#[test]
fn codex_turn_completed() {
    let n = CodexNormalizer;
    let line = r#"{
        "type": "turn.completed",
        "usage": {
            "input_tokens": 100,
            "output_tokens": 50,
            "cached_input_tokens": 20
        }
    }"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TurnCompleted { usage, .. } => {
            assert_eq!(usage.input_tokens, 100);
            assert_eq!(usage.output_tokens, 50);
            assert_eq!(usage.cached_tokens, 20);
        }
        other => panic!("expected TurnCompleted, got {other:?}"),
    }
}

#[test]
fn codex_non_json_returns_status() {
    let n = CodexNormalizer;
    let line = "not json at all";
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::Status { text, .. } => assert_eq!(text, "not json at all"),
        other => panic!("expected Status, got {other:?}"),
    }
}

#[test]
fn codex_empty_line_returns_none() {
    let n = CodexNormalizer;
    assert!(n.normalize("").is_none());
}

#[test]
fn codex_whitespace_line_returns_none() {
    let n = CodexNormalizer;
    assert!(n.normalize("   \n  ").is_none());
}

// ── Gemini tests ──────────────────────────────────────────────────────────────

#[test]
fn gemini_init() {
    let n = GeminiNormalizer;
    let line = r#"{"type":"init","session_id":"sess-xyz"}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TurnStarted {
            engine, session_id, ..
        } => {
            assert_eq!(engine, EngineKind::Gemini);
            assert_eq!(session_id, "sess-xyz");
        }
        other => panic!("expected TurnStarted, got {other:?}"),
    }
}

#[test]
fn gemini_message_assistant() {
    let n = GeminiNormalizer;
    let line = r#"{"type":"message","role":"assistant","content":"Here is the answer"}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TextDelta { text, stream, .. } => {
            assert_eq!(text, "Here is the answer");
            assert_eq!(stream, StreamKind::Output);
        }
        other => panic!("expected TextDelta, got {other:?}"),
    }
}

#[test]
fn gemini_message_non_assistant_returns_status() {
    let n = GeminiNormalizer;
    let line = r#"{"type":"message","role":"user","content":"prompt"}"#;
    let event = n.normalize(line).unwrap();
    assert!(matches!(event, AcpEvent::Status { .. }));
}

#[test]
fn gemini_result_top_level_and_nested_usage() {
    let n = GeminiNormalizer;

    let top = r#"{"type":"result","inputTokens":200,"outputTokens":80,"cachedTokens":10}"#;
    match n.normalize(top).unwrap() {
        AcpEvent::TurnCompleted { usage, .. } => {
            assert_eq!(
                usage,
                TokenUsage {
                    input_tokens: 200,
                    output_tokens: 80,
                    cached_tokens: 10,
                }
            );
        }
        other => panic!("expected TurnCompleted, got {other:?}"),
    }

    let nested =
        r#"{"type":"result","usage":{"inputTokens":300,"outputTokens":90,"cachedTokens":15}}"#;
    match n.normalize(nested).unwrap() {
        AcpEvent::TurnCompleted { usage, .. } => {
            assert_eq!(
                usage,
                TokenUsage {
                    input_tokens: 300,
                    output_tokens: 90,
                    cached_tokens: 15,
                }
            );
        }
        other => panic!("expected TurnCompleted, got {other:?}"),
    }
}

#[test]
fn gemini_tool_use() {
    let n = GeminiNormalizer;
    let line = r#"{"type":"tool_use","name":"bash","status":"done","exit_code":0,"output":"ok"}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::ToolCall {
            name,
            status,
            exit_code,
            output,
            ..
        } => {
            assert_eq!(name, "bash");
            assert_eq!(status, "done");
            assert_eq!(exit_code, Some(0));
            assert_eq!(output, "ok");
        }
        other => panic!("expected ToolCall, got {other:?}"),
    }
}

#[test]
fn gemini_non_json_returns_status() {
    let n = GeminiNormalizer;
    let line = "plain text output";
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::Status { text, .. } => assert_eq!(text, "plain text output"),
        other => panic!("expected Status, got {other:?}"),
    }
}

#[test]
fn gemini_empty_line_returns_none() {
    let n = GeminiNormalizer;
    assert!(n.normalize("").is_none());
}

// ── Shared behavior ───────────────────────────────────────────────────────────

#[test]
fn status_text_truncated_at_200_chars_ascii_and_unicode() {
    let n = CodexNormalizer;
    let long_ascii = "x".repeat(300);
    match n.normalize(&long_ascii).unwrap() {
        AcpEvent::Status { text, .. } => assert_eq!(text.chars().count(), 200),
        other => panic!("expected Status, got {other:?}"),
    }

    let long_unicode = "🦀".repeat(250);
    match n.normalize(&long_unicode).unwrap() {
        AcpEvent::Status { text, .. } => assert_eq!(text.chars().count(), 200),
        other => panic!("expected Status, got {other:?}"),
    }
}

#[test]
fn turn_completed_is_terminal() {
    let event = AcpEvent::TurnCompleted {
        usage: TokenUsage::default(),
        duration_ms: None,
        ts: Timestamp::now(),
    };
    assert!(event.is_terminal());
}

#[test]
fn text_delta_is_not_terminal() {
    let event = AcpEvent::TextDelta {
        text: "hi".into(),
        stream: StreamKind::Output,
        ts: Timestamp::now(),
    };
    assert!(!event.is_terminal());
}

#[test]
fn any_normalizer_dispatches_by_engine_kind() {
    let codex = AnyNormalizer::for_kind(&EngineKind::Codex);
    assert!(matches!(
        codex.normalize(r#"{"type":"thread.started","thread_id":"t1"}"#),
        Some(AcpEvent::TurnStarted {
            engine: EngineKind::Codex,
            ..
        })
    ));

    let gemini = AnyNormalizer::for_kind(&EngineKind::Gemini);
    assert!(matches!(
        gemini.normalize(r#"{"type":"init","session_id":"g1"}"#),
        Some(AcpEvent::TurnStarted {
            engine: EngineKind::Gemini,
            ..
        })
    ));

    let claude = AnyNormalizer::for_kind(&EngineKind::Claude);
    assert!(matches!(
        claude.normalize(r#"{"type":"system","subtype":"init","session_id":"c1"}"#),
        Some(AcpEvent::TurnStarted {
            engine: EngineKind::Claude,
            ..
        })
    ));

    let custom = AnyNormalizer::for_kind(&EngineKind::custom("my-tool").unwrap());
    assert!(matches!(
        custom.normalize("raw line"),
        Some(AcpEvent::TextDelta { .. })
    ));
}

// ── Claude tests ──────────────────────────────────────────────────────────────

#[test]
fn claude_system_init() {
    let n = ClaudeNormalizer;
    let line = r#"{"type":"system","subtype":"init","session_id":"claude-sess-1"}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TurnStarted {
            engine, session_id, ..
        } => {
            assert_eq!(engine, EngineKind::Claude);
            assert_eq!(session_id, "claude-sess-1");
        }
        other => panic!("expected TurnStarted, got {other:?}"),
    }
}

#[test]
fn claude_assistant_text_and_escapes() {
    let n = ClaudeNormalizer;
    let line = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hello\n"},{"type":"tool_use","id":"t1"},{"type":"text","text":"world"}]}}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TextDelta { text, stream, .. } => {
            assert_eq!(text, "Hello\nworld");
            assert_eq!(stream, StreamKind::Output);
        }
        other => panic!("expected TextDelta, got {other:?}"),
    }
}

#[test]
fn claude_assistant_without_text_returns_none() {
    let n = ClaudeNormalizer;
    let line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1"}]}}"#;
    assert!(n.normalize(line).is_none());
}

#[test]
fn claude_result_success() {
    let n = ClaudeNormalizer;
    let line = r#"{"type":"result","subtype":"success","input_tokens":120,"output_tokens":45,"duration_ms":900}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::TurnCompleted {
            usage, duration_ms, ..
        } => {
            assert_eq!(usage.input_tokens, 120);
            assert_eq!(usage.output_tokens, 45);
            assert_eq!(usage.cached_tokens, 0);
            assert_eq!(duration_ms, Some(900));
        }
        other => panic!("expected TurnCompleted, got {other:?}"),
    }
}

#[test]
fn claude_result_error() {
    let n = ClaudeNormalizer;
    let line = r#"{"type":"result","subtype":"error","error":"rate limited"}"#;
    let event = n.normalize(line).unwrap();
    match event {
        AcpEvent::Error { code, message, .. } => {
            assert_eq!(code, ErrorCode::AgentError);
            assert_eq!(message, "rate limited");
        }
        other => panic!("expected Error, got {other:?}"),
    }
}

// ── Passthrough tests ─────────────────────────────────────────────────────────

#[test]
fn passthrough_emits_text_delta_and_skips_blank_lines() {
    let n = PassthroughNormalizer;
    assert!(n.normalize("   ").is_none());

    let event = n.normalize("hello custom").unwrap();
    match event {
        AcpEvent::TextDelta { text, stream, .. } => {
            assert_eq!(text, "hello custom\n");
            assert_eq!(stream, StreamKind::Output);
        }
        other => panic!("expected TextDelta, got {other:?}"),
    }
}
