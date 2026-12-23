//! OpenAI-compatible Chat Completions (OpenAI and OpenRouter).

use std::time::Duration;

use futures_util::StreamExt;
use reqwest::RequestBuilder;
use serde_json::{json, Value};
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use super::{
    send_chunk, Completion, ConfiguredProvider, Kind, Message, Usage, MAX_TOKENS, TEMPERATURE,
};
use crate::error::{Error, Result};
use crate::retry::send_with_retry;
use crate::sse::{sse_data, LineBuffer};

fn post(provider: &ConfiguredProvider, path: &str, body: &Value) -> RequestBuilder {
    let request = provider
        .client
        .post(format!("{}{}", provider.base_url, path))
        .bearer_auth(provider.key())
        .json(body);
    match provider.kind {
        Kind::OpenRouter => request
            .header("HTTP-Referer", "https://github.com/gnwancode/shortcut-ai")
            .header("X-Title", "Shortcut AI"),
        Kind::OpenCode => request.header("x-opencode-session", "shortcutai-desktop"),
        _ => request,
    }
}

fn payload(messages: &[Message], model: &str, stream: bool) -> Value {
    let formatted: Vec<Value> = messages
        .iter()
        .map(|message| match &message.image {
            Some(image) => json!({
                "role": message.role,
                "content": [
                    {"type": "text", "text": message.content},
                    {
                        "type": "image_url",
                        "image_url": {
                            "url": format!("data:{};base64,{}", image.mime, image.base64)
                        }
                    }
                ]
            }),
            None => json!({"role": message.role, "content": message.content}),
        })
        .collect();

    let mut body = json!({
        "model": model,
        "messages": formatted,
        "temperature": TEMPERATURE,
        "max_tokens": MAX_TOKENS,
        "stream": stream,
    });
    if stream {
        // OpenAI-compatible providers only report usage in a stream when asked.
        body["stream_options"] = json!({ "include_usage": true });
    }
    body
}

fn parse_usage(value: Option<&Value>) -> Option<Usage> {
    let usage = value?;
    if usage.is_null() {
        return None;
    }
    Some(Usage {
        prompt_tokens: usage["prompt_tokens"].as_u64().unwrap_or(0),
        completion_tokens: usage["completion_tokens"].as_u64().unwrap_or(0),
        cost: usage["cost"].as_f64(),
    })
}

pub async fn complete(
    provider: &ConfiguredProvider,
    messages: &[Message],
    model: &str,
    cancel: &CancellationToken,
) -> Result<Completion> {
    let body = payload(messages, model, false);

    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(Error::msg("cancelled")),
        result = send_with_retry(provider.name(), || post(provider, "/chat/completions", &body)) => result?,
    };

    let value: Value = response.json().await?;
    let text = value["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    Ok(Completion {
        text,
        model: model.to_string(),
        provider: provider.name().to_string(),
        usage: parse_usage(value.get("usage")),
    })
}

pub async fn stream(
    provider: &ConfiguredProvider,
    messages: &[Message],
    model: &str,
    tx: Sender<String>,
    cancel: &CancellationToken,
) -> Result<Completion> {
    let body = payload(messages, model, true);

    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(Error::msg("cancelled")),
        result = send_with_retry(provider.name(), || post(provider, "/chat/completions", &body)) => result?,
    };

    let mut stream = response.bytes_stream();
    let mut lines = LineBuffer::new();
    let mut text = String::new();
    let mut usage: Option<Usage> = None;

    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::msg("cancelled")),
            next = stream.next() => next,
        };

        let Some(chunk) = next else {
            break;
        };
        let chunk = chunk?;

        for line in lines.push(&chunk)? {
            let Some(data) = sse_data(&line) else {
                continue;
            };
            if data.trim() == "[DONE]" {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(data) else {
                continue;
            };

            if let Some(error) = value.get("error") {
                let message = error["message"].as_str().unwrap_or("provider error");
                return Err(Error::msg(format!(
                    "{} API error: {message}",
                    provider.name()
                )));
            }

            if let Some(delta) = value["choices"][0]["delta"]["content"].as_str() {
                if !delta.is_empty() {
                    text.push_str(delta);
                    send_chunk(&tx, delta).await?;
                }
            }
            if let Some(parsed) = parse_usage(value.get("usage")) {
                usage = Some(parsed);
            }
        }
    }

    Ok(Completion {
        text,
        model: model.to_string(),
        provider: provider.name().to_string(),
        usage,
    })
}

fn models_request(provider: &ConfiguredProvider) -> RequestBuilder {
    let request = provider
        .client
        .get(format!("{}/models", provider.base_url))
        .bearer_auth(provider.key());
    if provider.kind == Kind::OpenCode {
        request.header("x-opencode-session", "shortcutai-desktop")
    } else {
        request
    }
}

fn fallback_models(provider: &ConfiguredProvider) -> Vec<String> {
    if provider.kind == Kind::OpenAI {
        vec![
            "gpt-4o".to_string(),
            "gpt-4o-mini".to_string(),
            "o3-mini".to_string(),
        ]
    } else {
        vec![provider.default_model.clone()]
    }
}

fn parse_models(provider: &ConfiguredProvider, value: &Value) -> Vec<String> {
    let mut models: Vec<String> = value["data"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry["id"].as_str().map(str::to_string))
                .filter(|id| {
                    if provider.kind == Kind::OpenAI {
                        id.contains("gpt") || id.starts_with("o1") || id.starts_with("o3")
                    } else {
                        true
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    models.sort();
    models.dedup();
    models.truncate(80);
    models
}

/// One request that returns both reachability and the model list. Keeps slow
/// provider endpoints (e.g. OpenCode Go) from paying twice for health + list.
pub async fn probe(provider: &ConfiguredProvider) -> (bool, Vec<String>) {
    let response = models_request(provider)
        .timeout(Duration::from_secs(12))
        .send()
        .await;
    let Ok(response) = response else {
        return (false, fallback_models(provider));
    };
    if !response.status().is_success() {
        return (false, fallback_models(provider));
    }
    let Ok(value) = response.json::<Value>().await else {
        return (false, fallback_models(provider));
    };
    let models = parse_models(provider, &value);
    if models.is_empty() {
        (true, fallback_models(provider))
    } else {
        (true, models)
    }
}

pub async fn list_models(provider: &ConfiguredProvider) -> Result<Vec<String>> {
    Ok(probe(provider).await.1)
}

pub async fn health(provider: &ConfiguredProvider) -> bool {
    probe(provider).await.0
}
