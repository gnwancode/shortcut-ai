//! Anthropic Messages API.

use std::time::Duration;

use futures_util::StreamExt;
use reqwest::RequestBuilder;
use serde_json::{json, Value};
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use super::{send_chunk, Completion, ConfiguredProvider, Message, Usage, MAX_TOKENS, TEMPERATURE};
use crate::error::{Error, Result};
use crate::retry::send_with_retry;
use crate::sse::{sse_data, LineBuffer};

const ANTHROPIC_VERSION: &str = "2023-06-01";

fn post(provider: &ConfiguredProvider, path: &str, body: &Value) -> RequestBuilder {
    provider
        .client
        .post(format!("{}{}", provider.base_url, path))
        .header("x-api-key", provider.key())
        .header("anthropic-version", ANTHROPIC_VERSION)
        .json(body)
}

fn payload(messages: &[Message], model: &str, stream: bool) -> Value {
    let mut system_parts: Vec<String> = Vec::new();
    let mut formatted: Vec<Value> = Vec::new();

    for message in messages {
        if message.role == "system" {
            system_parts.push(message.content.clone());
            continue;
        }
        formatted.push(match &message.image {
            Some(image) => json!({
                "role": message.role,
                "content": [
                    {
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": image.mime,
                            "data": image.base64
                        }
                    },
                    {"type": "text", "text": message.content}
                ]
            }),
            None => json!({"role": message.role, "content": message.content}),
        });
    }

    let mut body = json!({
        "model": model,
        "messages": formatted,
        "temperature": TEMPERATURE,
        "max_tokens": MAX_TOKENS,
        "stream": stream,
    });
    if !system_parts.is_empty() {
        body["system"] = Value::String(system_parts.join("\n\n"));
    }
    body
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
        result = send_with_retry(provider.name(), || post(provider, "/messages", &body)) => result?,
    };

    let value: Value = response.json().await?;
    let text = value["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect::<String>()
        })
        .unwrap_or_default();

    Ok(Completion {
        text,
        model: model.to_string(),
        provider: provider.name().to_string(),
        usage: Some(Usage {
            prompt_tokens: value["usage"]["input_tokens"].as_u64().unwrap_or(0),
            completion_tokens: value["usage"]["output_tokens"].as_u64().unwrap_or(0),
            cost: None,
        }),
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
        result = send_with_retry(provider.name(), || post(provider, "/messages", &body)) => result?,
    };

    let mut stream = response.bytes_stream();
    let mut lines = LineBuffer::new();
    let mut text = String::new();
    let mut prompt_tokens = 0u64;
    let mut completion_tokens = 0u64;

    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::msg("cancelled")),
            next = stream.next() => next,
        };

        let Some(chunk) = next else {
            break;
        };
        let chunk = chunk?;

        for line in lines.push(&chunk) {
            let Some(data) = sse_data(&line) else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<Value>(data) else {
                continue;
            };

            match value["type"].as_str().unwrap_or_default() {
                "content_block_delta" => {
                    if let Some(delta) = value["delta"]["text"].as_str() {
                        if !delta.is_empty() {
                            text.push_str(delta);
                            send_chunk(&tx, delta).await?;
                        }
                    }
                }
                "message_start" => {
                    prompt_tokens = value["message"]["usage"]["input_tokens"]
                        .as_u64()
                        .unwrap_or(prompt_tokens);
                }
                "message_delta" => {
                    if let Some(tokens) = value["usage"]["output_tokens"].as_u64() {
                        completion_tokens = tokens;
                    }
                }
                "error" => {
                    let message = value["error"]["message"]
                        .as_str()
                        .unwrap_or("anthropic streaming error");
                    return Err(Error::msg(format!("Anthropic API error: {message}")));
                }
                _ => {}
            }
        }
    }

    Ok(Completion {
        text,
        model: model.to_string(),
        provider: provider.name().to_string(),
        usage: Some(Usage {
            prompt_tokens,
            completion_tokens,
            cost: None,
        }),
    })
}

const FALLBACK_MODELS: [&str; 3] = [
    "claude-sonnet-4-20250514",
    "claude-haiku-4-20250414",
    "claude-opus-4-20250918",
];

pub async fn list_models(provider: &ConfiguredProvider) -> Result<Vec<String>> {
    let fallback = || {
        FALLBACK_MODELS
            .iter()
            .map(|model| model.to_string())
            .collect::<Vec<_>>()
    };

    let response = provider
        .client
        .get(format!("{}/models?limit=20", provider.base_url))
        .header("x-api-key", provider.key())
        .header("anthropic-version", ANTHROPIC_VERSION)
        .timeout(Duration::from_secs(6))
        .send()
        .await;

    let Ok(response) = response else {
        return Ok(fallback());
    };
    if !response.status().is_success() {
        return Ok(fallback());
    }
    let Ok(value) = response.json::<Value>().await else {
        return Ok(fallback());
    };

    let mut models: Vec<String> = value["data"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    models.sort();
    models.truncate(20);
    if models.is_empty() {
        Ok(fallback())
    } else {
        Ok(models)
    }
}

pub async fn health(provider: &ConfiguredProvider) -> bool {
    provider
        .client
        .get(format!("{}/models?limit=1", provider.base_url))
        .header("x-api-key", provider.key())
        .header("anthropic-version", ANTHROPIC_VERSION)
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .map(|response| response.status().is_success())
        .unwrap_or(false)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_message_moves_to_top_level() {
        let messages = vec![
            Message {
                role: "system".to_string(),
                content: "guard".to_string(),
                image: None,
            },
            Message {
                role: "user".to_string(),
                content: "hi".to_string(),
                image: None,
            },
        ];
        let body = payload(&messages, "model", false);
        assert_eq!(body["system"], "guard");
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
        assert_eq!(body["messages"][0]["role"], "user");
    }
}
