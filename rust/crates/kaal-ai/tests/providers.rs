use kaal_ai::testing::{MockResponse, MockTransport};
use kaal_ai::{
    AnthropicProvider, ChatProvider, ChatRequest, GeminiProvider, OpenAiProvider, WireMessage,
};
use kaal_core::{KaalError, ProviderConfig, ProviderKind, Role};
use kaal_security::SecretString;

fn openai_config() -> ProviderConfig {
    ProviderConfig::new(ProviderKind::OpenRouter, "OpenRouter")
}

#[tokio::test]
async fn openai_stream_accumulates_text_and_tool_calls() {
    let transport = MockTransport::new(vec![MockResponse::sse([
        r#"{"choices":[{"delta":{"content":"Hel"}}]}"#,
        r#"{"choices":[{"delta":{"content":"lo"}}]}"#,
        r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"memory.search","arguments":"{\"query\":"}}]}}]}"#,
        r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"rust\"}"}}]}}]}"#,
        r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":12,"completion_tokens":7}}"#,
        "[DONE]",
    ])]);
    let provider = OpenAiProvider::new(
        transport.clone(),
        openai_config(),
        Some(SecretString::new("sk-test")),
    );
    let mut deltas = String::new();
    let mut tool_events = 0;
    let outcome = provider
        .stream(
            ChatRequest::new("anthropic/claude-sonnet-4")
                .system("be brief")
                .message(WireMessage::text(Role::User, "search memory")),
            &mut |chunk| match chunk {
                kaal_ai::ChatChunk::Delta(text) => deltas.push_str(&text),
                kaal_ai::ChatChunk::ToolCall(_) => tool_events += 1,
                _ => {}
            },
        )
        .await
        .unwrap();

    assert_eq!(outcome.content, "Hello");
    assert_eq!(deltas, "Hello");
    assert_eq!(outcome.tool_calls.len(), 1);
    assert_eq!(outcome.tool_calls[0].name, "memory.search");
    assert_eq!(outcome.tool_calls[0].arguments["query"], "rust");
    assert_eq!(tool_events, 1);
    assert_eq!(outcome.usage.input_tokens, 12);
    assert_eq!(outcome.usage.output_tokens, 7);
    assert_eq!(outcome.finish_reason.as_deref(), Some("tool_calls"));

    let request = transport.last_request().unwrap();
    assert!(request.url.ends_with("/chat/completions"));
    assert_eq!(
        request.headers.get("authorization").unwrap(),
        "Bearer sk-test"
    );
    let body = transport.last_body().unwrap();
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["role"], "system");
}

#[tokio::test]
async fn openai_non_streaming_parses_message_and_tools() {
    let transport = MockTransport::new(vec![MockResponse::json(serde_json::json!({
        "choices": [{
            "message": {
                "content": "Done",
                "tool_calls": [{
                    "id": "call_9",
                    "function": {"name": "fs.read", "arguments": "{\"path\":\"notes.txt\"}"}
                }]
            },
            "finish_reason": "stop"
        }],
        "usage": {"prompt_tokens": 3, "completion_tokens": 4}
    }))]);
    let provider = OpenAiProvider::new(transport, openai_config(), Some(SecretString::new("k")));
    let outcome = provider
        .complete(ChatRequest::new("openai/gpt-4.1").message(WireMessage::text(Role::User, "hi")))
        .await
        .unwrap();
    assert_eq!(outcome.content, "Done");
    assert_eq!(outcome.tool_calls[0].arguments["path"], "notes.txt");
    assert_eq!(outcome.usage.total(), 7);
}

#[tokio::test]
async fn openai_auth_error_is_normalized() {
    let transport = MockTransport::new(vec![MockResponse::raw(
        401,
        r#"{"error":{"message":"Incorrect API key provided"}}"#,
    )]);
    let provider = OpenAiProvider::new(transport, openai_config(), Some(SecretString::new("bad")));
    let error = provider
        .complete(ChatRequest::new("m").message(WireMessage::text(Role::User, "hi")))
        .await
        .unwrap_err();
    assert!(matches!(error, KaalError::Auth(_)), "got {error:?}");
    assert!(error.requires_user_action());
}

#[tokio::test]
async fn openai_rate_limit_is_retryable() {
    let transport = MockTransport::new(vec![MockResponse::raw(
        429,
        r#"{"error":{"message":"Rate limit reached"}}"#,
    )]);
    let provider = OpenAiProvider::new(transport, openai_config(), Some(SecretString::new("k")));
    let error = provider
        .complete(ChatRequest::new("m").message(WireMessage::text(Role::User, "hi")))
        .await
        .unwrap_err();
    assert!(matches!(error, KaalError::RateLimited { .. }));
    assert!(error.retryable());
}

#[tokio::test]
async fn openai_discovery_maps_models() {
    let transport = MockTransport::new(vec![MockResponse::json(serde_json::json!({
        "data": [
            {"id": "anthropic/claude-sonnet-4", "name": "Claude Sonnet 4", "context_length": 200000},
            {"id": "custom/unknown-model"}
        ]
    }))]);
    let provider = OpenAiProvider::new(transport, openai_config(), Some(SecretString::new("k")));
    let models = provider.discover_models().await.unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].context_window, Some(200_000));
    assert!(models[0].capabilities.vision);
}

#[tokio::test]
async fn anthropic_stream_reads_named_events() {
    let blocks = vec![
        r#"event: message_start
data: {"type":"message_start","message":{"usage":{"input_tokens":21}}}"#,
        r#"event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Kyoto"}}"#,
        r#"event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" in April"}}"#,
        r#"event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":9}}"#,
    ];
    let transport = MockTransport::new(vec![MockResponse::sse_raw(blocks)]);
    let config = ProviderConfig::new(ProviderKind::Anthropic, "Anthropic");
    let provider = AnthropicProvider::new(transport.clone(), config, SecretString::new("sk-ant"));
    let mut streamed = String::new();
    let outcome = provider
        .stream(
            ChatRequest::new("claude-sonnet-4-20250514")
                .message(WireMessage::text(Role::User, "plan a trip")),
            &mut |chunk| {
                if let kaal_ai::ChatChunk::Delta(text) = chunk {
                    streamed.push_str(&text);
                }
            },
        )
        .await
        .unwrap();
    assert_eq!(streamed, "Kyoto in April");
    assert_eq!(outcome.content, "Kyoto in April");
    assert_eq!(outcome.usage.input_tokens, 21);
    assert_eq!(outcome.usage.output_tokens, 9);
    assert_eq!(outcome.finish_reason.as_deref(), Some("end_turn"));

    let request = transport.last_request().unwrap();
    assert_eq!(
        request.headers.get("anthropic-version").unwrap(),
        "2023-06-01"
    );
    assert_eq!(request.headers.get("x-api-key").unwrap(), "sk-ant");
}

#[tokio::test]
async fn anthropic_tool_use_is_parsed() {
    let transport = MockTransport::new(vec![MockResponse::json(serde_json::json!({
        "content": [
            {"type": "text", "text": "Checking"},
            {"type": "tool_use", "id": "toolu_1", "name": "memory.search", "input": {"query": "deploy"}}
        ],
        "usage": {"input_tokens": 5, "output_tokens": 6},
        "stop_reason": "tool_use"
    }))]);
    let config = ProviderConfig::new(ProviderKind::Anthropic, "Anthropic");
    let provider = AnthropicProvider::new(transport, config, SecretString::new("k"));
    let outcome = provider
        .complete(ChatRequest::new("claude").message(WireMessage::text(Role::User, "hi")))
        .await
        .unwrap();
    assert_eq!(outcome.content, "Checking");
    assert_eq!(outcome.tool_calls[0].id, "toolu_1");
    assert_eq!(outcome.tool_calls[0].arguments["query"], "deploy");
}

#[tokio::test]
async fn gemini_stream_parses_sse() {
    let transport = MockTransport::new(vec![MockResponse::sse([
        r#"{"candidates":[{"content":{"parts":[{"text":"Hello"}]}}]}"#,
        r#"{"candidates":[{"content":{"parts":[{"text":" there"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":8,"candidatesTokenCount":3}}"#,
    ])]);
    let config = ProviderConfig::new(ProviderKind::Google, "Google AI Studio");
    let provider = GeminiProvider::new(transport.clone(), config, SecretString::new("gm-key"));
    let mut streamed = String::new();
    let outcome = provider
        .stream(
            ChatRequest::new("gemini-2.5-flash").message(WireMessage::text(Role::User, "hello")),
            &mut |chunk| {
                if let kaal_ai::ChatChunk::Delta(text) = chunk {
                    streamed.push_str(&text);
                }
            },
        )
        .await
        .unwrap();
    assert_eq!(streamed, "Hello there");
    assert_eq!(outcome.usage.output_tokens, 3);
    let url = transport.last_request().unwrap().url;
    assert!(url.contains("streamGenerateContent?alt=sse"));
    assert!(url.contains("key=gm-key"));
}

#[tokio::test]
async fn gemini_function_calls_are_converted() {
    let transport = MockTransport::new(vec![MockResponse::json(serde_json::json!({
        "candidates": [{
            "content": {"parts": [
                {"text": "Let me check"},
                {"functionCall": {"name": "memory.search", "args": {"query": "notes"}}}
            ]},
            "finishReason": "STOP"
        }]
    }))]);
    let config = ProviderConfig::new(ProviderKind::Google, "Google");
    let provider = GeminiProvider::new(transport, config, SecretString::new("k"));
    let outcome = provider
        .complete(ChatRequest::new("gemini-2.5-pro").message(WireMessage::text(Role::User, "find")))
        .await
        .unwrap();
    assert_eq!(outcome.tool_calls[0].name, "memory.search");
    assert_eq!(outcome.tool_calls[0].arguments["query"], "notes");
}

#[tokio::test]
async fn health_check_reports_reachability() {
    let transport = MockTransport::new(vec![MockResponse::json(
        serde_json::json!({"data": [{"id": "a"}]}),
    )]);
    let provider = OpenAiProvider::new(transport, openai_config(), Some(SecretString::new("k")));
    let health = provider.health().await.unwrap();
    assert!(health.ok);
    assert_eq!(health.model_count, Some(1));
}

#[tokio::test]
async fn health_check_reports_failure() {
    let transport = MockTransport::new(vec![MockResponse::Failure(KaalError::Network(
        "unreachable".into(),
    ))]);
    let provider = OpenAiProvider::new(transport, openai_config(), Some(SecretString::new("k")));
    let health = provider.health().await.unwrap();
    assert!(!health.ok);
    assert!(health.detail.contains("unreachable"));
}

#[tokio::test]
async fn retry_recovers_from_transient_failure() {
    let transport = MockTransport::new(vec![
        MockResponse::Failure(KaalError::Network("reset".into())),
        MockResponse::json(serde_json::json!({
            "choices": [{"message": {"content": "recovered"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1}
        })),
    ]);
    let provider = OpenAiProvider::new(transport, openai_config(), Some(SecretString::new("k")));
    let request = ChatRequest::new("m").message(WireMessage::text(Role::User, "hi"));
    let outcome = kaal_ai::with_retry(
        kaal_ai::RetryPolicy {
            max_attempts: 2,
            base_delay_ms: 1,
            max_delay_ms: 2,
        },
        |_| provider.complete(request.clone()),
    )
    .await
    .unwrap();
    assert_eq!(outcome.content, "recovered");
}
