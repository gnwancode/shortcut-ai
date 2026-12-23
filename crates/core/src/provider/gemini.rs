//! Google Gemini `generateContent` API.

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

fn model_path(model: &str) -> &str {
    model.strip_prefix("models/").unwrap_or(model)
}

fn request(
    provider: &ConfiguredProvider,
    model: &str,
    method: &str,
    stream: bool,
    body: Option<&Value>,
) -> RequestBuilder {
    let mut url = format!(
        "{}/models/{}:{}",
        provider.base_url,
        model_path(model),
        method
    );
    if stream {
        url.push_str("?alt=sse");
    }

    // The key travels in a header: URLs end up in error messages and logs.
    let builder = provider
        .client
        .post(url)
        .header("x-goog-api-key", provider.key());
    match body {
        Some(value) => builder.json(value),
        None => builder.header("content-length", "0"),
    }
}

fn payload(messages: &[Message]) -> Value {
    let mut system_parts: Vec<String> = Vec::new();
    let mut contents: Vec<Value> = Vec::new();

    for message in messages {
        if message.role == "system" {
            system_parts.push(message.content.clone());
            continue;
        }
        let mut parts: Vec<Value> = Vec::new();
        if !message.content.is_empty() {
            parts.push(json!({"text": message.content}));
        }
        if let Some(image) = &message.image {
            parts.push(json!({
                "inlineData": {
                    "mimeType": image.mime,
                    "data": image.base64
                }
            }));
        }
        contents.push(json!({
            "role": if message.role == "assistant" { "model" } else { "user" },
            "parts": parts
        }));
    }

    let mut body = json!({
        "contents": contents,
        "generationConfig": {
            "temperature": TEMPERATURE,
            "maxOutputTokens": MAX_TOKENS,
        }
    });
    if !system_parts.is_empty() {
        body["systemInstruction"] = json!({
            "parts": [{"text": system_parts.join("\n\n")}]
        });
    }
    body
}

fn candidate_text(value: &Value) -> String {
    value["candidates"]
        .as_array()
        .and_then(|candidates| candidates.first())
        .map(|candidate| {
            candidate["content"]["parts"]
                .as_array()
                .map(|parts| {
                    parts
                        .iter()
                        .filter_map(|part| part["text"].as_str())
                        .collect::<String>()
                })
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

fn usage_of(value: &Value) -> Option<Usage> {
    let usage = &value["usageMetadata"];
    if usage.is_null() {
        return None;
    }
    Some(Usage {
        prompt_tokens: usage["promptTokenCount"].as_u64().unwrap_or(0),
        completion_tokens: usage["candidatesTokenCount"].as_u64().unwrap_or(0),
        cost: None,
    })
}

pub async fn complete(
    provider: &ConfiguredProvider,
    messages: &[Message],
    model: &str,
    cancel: &CancellationToken,
) -> Result<Completion> {
    let body = payload(messages);

    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(Error::msg("cancelled")),
        result = send_with_retry(provider.name(), || request(provider, model, "generateContent", false, Some(&body))) => result?,
    };

    let value: Value = response.json().await?;
    Ok(Completion {
        text: candidate_text(&value),
        model: model.to_string(),
        provider: provider.name().to_string(),
        usage: usage_of(&value),
    })
}

pub async fn stream(
    provider: &ConfiguredProvider,
    messages: &[Message],
    model: &str,
    tx: Sender<String>,
    cancel: &CancellationToken,
) -> Result<Completion> {
    let body = payload(messages);

    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(Error::msg("cancelled")),
        result = send_with_retry(provider.name(), || request(provider, model, "streamGenerateContent", true, Some(&body))) => result?,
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
            let Ok(value) = serde_json::from_str::<Value>(data) else {
                continue;
            };

            if let Some(error) = value.get("error") {
                let message = error["message"].as_str().unwrap_or("gemini error");
                return Err(Error::msg(format!("Gemini API error: {message}")));
            }

            let delta = candidate_text(&value);
            if !delta.is_empty() {
                text.push_str(&delta);
                send_chunk(&tx, delta).await?;
            }
            if let Some(parsed) = usage_of(&value) {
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

pub async fn list_models(provider: &ConfiguredProvider) -> Result<Vec<String>> {
    let fallback = || vec!["gemini-2.5-flash".to_string(), "gemini-2.5-pro".to_string()];

    let response = provider
        .client
        .get(format!("{}/models", provider.base_url))
        .header("x-goog-api-key", provider.key())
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

    let mut models: Vec<String> = value["models"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry["name"].as_str())
                .filter(|name| name.to_ascii_lowercase().contains("gemini"))
                .map(|name| name.trim_start_matches("models/").to_string())
                .collect()
        })
        .unwrap_or_default();
    models.sort();
    models.dedup();
    if models.is_empty() {
        Ok(fallback())
    } else {
        Ok(models)
    }
}

pub async fn health(provider: &ConfiguredProvider) -> bool {
    provider
        .client
        .get(format!("{}/models", provider.base_url))
        .header("x-goog-api-key", provider.key())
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
    fn system_message_moves_to_system_instruction() {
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
        let body = payload(&messages);
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "guard");
        assert_eq!(body["contents"].as_array().unwrap().len(), 1);
    }
}
