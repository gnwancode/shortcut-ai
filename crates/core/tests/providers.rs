//! Wire-level tests for the streaming parsers.
//!
//! Each provider has a slightly different envelope (SSE vs NDJSON, `delta.text`
//! vs `content` arrays), so these tests pin the exact shapes the desktop app
//! relies on.

use shortcut_core::provider::{ConfiguredProvider, Kind, Message};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn message() -> Message {
    Message {
        role: "user".to_string(),
        content: "hi".to_string(),
        image: None,
    }
}

fn provider(kind: Kind, base_url: String) -> ConfiguredProvider {
    ConfiguredProvider {
        kind,
        api_key: Some("test-key".to_string()),
        base_url,
        default_model: "test-model".to_string(),
        client: reqwest::Client::new(),
    }
}

async fn collect(
    provider: ConfiguredProvider,
) -> (Vec<String>, shortcut_core::provider::Completion) {
    let (tx, mut rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();
    let task = tokio::spawn(async move {
        provider
            .stream(&[message()], Some("test-model"), tx, &cancel)
            .await
    });

    let mut chunks = Vec::new();
    while let Some(chunk) = rx.recv().await {
        chunks.push(chunk);
    }
    let completion = task.await.expect("task panicked").expect("stream failed");
    (chunks, completion)
}

#[tokio::test]
async fn openai_sse_stream() {
    let server = MockServer::start().await;
    let body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{}}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n",
        "data: [DONE]\n\n"
    );

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let (chunks, completion) = collect(provider(Kind::OpenAI, server.uri())).await;

    assert_eq!(chunks, vec!["Hel", "lo"]);
    assert_eq!(completion.text, "Hello");
    assert_eq!(completion.provider, "openai");
    assert_eq!(completion.usage.as_ref().unwrap().prompt_tokens, 3);
}

#[tokio::test]
async fn openrouter_comment_lines_are_ignored() {
    let server = MockServer::start().await;
    let body = concat!(
        ": OPENROUTER PROCESSING\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n",
        "data: [DONE]\n\n"
    );

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let (chunks, completion) = collect(provider(Kind::OpenRouter, server.uri())).await;
    assert_eq!(chunks, vec!["ok"]);
    assert_eq!(completion.text, "ok");
}

#[tokio::test]
async fn anthropic_event_stream() {
    let server = MockServer::start().await;
    let body = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":9}}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Hai \"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"kamu\"}}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":4}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n"
    );

    Mock::given(method("POST"))
        .and(path("/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let (chunks, completion) = collect(provider(Kind::Anthropic, server.uri())).await;

    assert_eq!(chunks, vec!["Hai ", "kamu"]);
    assert_eq!(completion.text, "Hai kamu");
    assert_eq!(completion.usage.as_ref().unwrap().prompt_tokens, 9);
    assert_eq!(completion.usage.as_ref().unwrap().completion_tokens, 4);
}

#[tokio::test]
async fn gemini_sse_stream() {
    let server = MockServer::start().await;
    let body = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Gem\"}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"ini\"}]}}]}\n\n"
    );

    Mock::given(method("POST"))
        .and(path("/models/test-model:streamGenerateContent"))
        .and(wiremock::matchers::header("x-goog-api-key", "test-key"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let (chunks, completion) = collect(provider(Kind::Gemini, server.uri())).await;

    assert_eq!(chunks, vec!["Gem", "ini"]);
    assert_eq!(completion.text, "Gemini");
}

#[tokio::test]
async fn ollama_ndjson_stream() {
    let server = MockServer::start().await;
    let body = concat!(
        "{\"message\":{\"content\":\"Ha\"},\"done\":false}\n",
        "{\"message\":{\"content\":\"lo\"},\"done\":false}\n",
        "{\"done\":true,\"prompt_eval_count\":7,\"eval_count\":2}\n"
    );

    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/x-ndjson")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let (chunks, completion) = collect(provider(Kind::Ollama, server.uri())).await;

    assert_eq!(chunks, vec!["Ha", "lo"]);
    assert_eq!(completion.text, "Halo");
    assert_eq!(completion.usage.as_ref().unwrap().completion_tokens, 2);
}

#[tokio::test]
async fn provider_error_body_is_surfaced() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_string("{\"error\":{\"message\":\"model does not exist\"}}"),
        )
        .mount(&server)
        .await;

    let provider = provider(Kind::OpenAI, server.uri());
    let (tx, _rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    let error = provider
        .stream(&[message()], None, tx, &cancel)
        .await
        .unwrap_err();

    let text = error.to_string();
    assert!(text.contains("400"), "unexpected error: {text}");
    assert!(
        text.contains("model does not exist"),
        "unexpected error: {text}"
    );
}

#[tokio::test]
async fn opencode_probe_returns_models_in_one_request() {
    let server = MockServer::start().await;
    let body =
        r#"{"object":"list","data":[{"id":"deepseek-v4.1-flash"},{"id":"claude-haiku-5-5"}]}"#;

    Mock::given(method("GET"))
        .and(path("/models"))
        .and(wiremock::matchers::header(
            "x-opencode-session",
            "shortcutai-desktop",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .expect(1)
        .mount(&server)
        .await;

    let provider = provider(Kind::OpenCode, server.uri());
    let (healthy, models) = provider.probe().await;
    assert!(healthy);
    assert_eq!(models, vec!["claude-haiku-5-5", "deepseek-v4.1-flash"]);
}

#[tokio::test]
async fn opencode_probe_falls_back_when_offline() {
    let provider = provider(Kind::OpenCode, "http://127.0.0.1:1".to_string());
    let (healthy, models) = provider.probe().await;
    assert!(!healthy);
    assert_eq!(models, vec!["test-model"]);
}

#[tokio::test]
async fn cancellation_stops_the_stream() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string("data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\n"),
        )
        .mount(&server)
        .await;

    let provider = provider(Kind::OpenAI, server.uri());
    let (tx, _rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    cancel.cancel();

    let error = provider
        .stream(&[message()], None, tx, &cancel)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("cancelled"));
}
