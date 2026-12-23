//! Ollama local chat API (NDJSON streaming).

use std::time::Duration;

use futures_util::StreamExt;
use reqwest::RequestBuilder;
use serde_json::{json, Value};
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use super::{send_chunk, Completion, ConfiguredProvider, Message, Usage, MAX_TOKENS, TEMPERATURE};
use crate::error::{Error, Result};
use crate::retry::send_with_retry;
use crate::sse::LineBuffer;

fn post(provider: &ConfiguredProvider, path: &str, body: &Value) -> RequestBuilder {
    provider
        .client
        .post(format!("{}{}", provider.base_url, path))
        .json(body)
}

fn payload(messages: &[Message], model: &str, stream: bool) -> Value {
    let formatted: Vec<Value> = messages
        .iter()
        .map(|message| {
            let mut entry = json!({
                "role": message.role,
                "content": message.content,
            });
            if let Some(image) = &message.image {
                entry["images"] = json!([image.base64]);
            }
            entry
        })
        .collect();

    json!({
        "model": model,
        "messages": formatted,
        "stream": stream,
        "options": {
            "temperature": TEMPERATURE,
            "num_predict": MAX_TOKENS,
        }
    })
}

fn usage_of(value: &Value) -> Option<Usage> {
    let prompt = value["prompt_eval_count"].as_u64();
    let completion = value["eval_count"].as_u64();
    if prompt.is_none() && completion.is_none() {
        return None;
    }
    Some(Usage {
        prompt_tokens: prompt.unwrap_or(0),
        completion_tokens: completion.unwrap_or(0),
        cost: None,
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
        result = send_with_retry(provider.name(), || post(provider, "/api/chat", &body)) => result?,
    };

    let value: Value = response.json().await?;
    if let Some(error) = value["error"].as_str() {
        return Err(Error::msg(format!("Ollama error: {error}")));
    }

    Ok(Completion {
        text: value["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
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
    let body = payload(messages, model, true);

    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(Error::msg("cancelled")),
        result = send_with_retry(provider.name(), || post(provider, "/api/chat", &body)) => result?,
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
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if let Some(error) = value["error"].as_str() {
                return Err(Error::msg(format!("Ollama error: {error}")));
            }
            if let Some(delta) = value["message"]["content"].as_str() {
                if !delta.is_empty() {
                    text.push_str(delta);
                    send_chunk(&tx, delta).await?;
                }
            }
            if let Some(parsed) = usage_of(&value) {
                usage = Some(parsed);
            }
            if value["done"].as_bool().unwrap_or(false) {
                break;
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
    let response = provider
        .client
        .get(format!("{}/api/tags", provider.base_url))
        .timeout(Duration::from_secs(6))
        .send()
        .await;

    let Ok(response) = response else {
        return Ok(vec!["llama3.2".to_string()]);
    };
    if !response.status().is_success() {
        return Ok(vec!["llama3.2".to_string()]);
    }
    let Ok(value) = response.json::<Value>().await else {
        return Ok(vec!["llama3.2".to_string()]);
    };

    let mut models: Vec<String> = value["models"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    models.sort();
    if models.is_empty() {
        Ok(vec!["llama3.2".to_string()])
    } else {
        Ok(models)
    }
}

pub async fn health(provider: &ConfiguredProvider) -> bool {
    provider
        .client
        .get(format!("{}/api/tags", provider.base_url))
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .map(|response| response.status().is_success())
        .unwrap_or(false)
}
