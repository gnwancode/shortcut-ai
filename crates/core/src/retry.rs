//! Shared retry / error helpers for HTTP providers.

use std::time::Duration;

use reqwest::{RequestBuilder, Response};

use crate::error::{Error, Result};
use crate::util::{jitter_ms, truncate_chars};

const RETRYABLE_STATUS: [u16; 6] = [408, 429, 500, 502, 503, 504];
const MAX_ATTEMPTS: u32 = 3;

pub fn is_retryable_status(status: u16) -> bool {
    RETRYABLE_STATUS.contains(&status)
}

pub fn is_retryable_message(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    [
        "unavailable",
        "overloaded",
        "rate limit",
        "rate_limit",
        "timeout",
        "timed out",
        "capacity",
        "connection",
        "refused",
        "reset",
        "temporarily",
    ]
    .iter()
    .any(|needle| message.contains(needle))
}

pub fn response_error(provider: &str, status: u16, body: &str) -> Error {
    let snippet = truncate_chars(body.trim().replace('\n', " ").as_str(), 240);
    let detail = if snippet.is_empty() {
        String::new()
    } else {
        format!(" Detail: {snippet}")
    };
    let message = match status {
        401 | 403 => format!(
            "Kunci API {provider} tidak valid atau tidak punya akses. Periksa kembali di Pengaturan → Provider AI."
        ),
        404 if body.to_ascii_lowercase().contains("model") => format!(
            "Model tidak ditemukan di {provider}. Pilih model lain di Pengaturan → Provider AI."
        ),
        404 => format!("Endpoint {provider} tidak ditemukan. Periksa Base URL provider."),
        408 => format!("Koneksi ke {provider} timeout. Coba lagi."),
        429 => format!(
            "Kuota atau rate limit {provider} tercapai. Tunggu sebentar lalu coba lagi."
        ),
        400 => format!(
            "Permintaan ditolak {provider} (HTTP 400). Periksa model atau ukuran konteks.{detail}"
        ),
        500..=599 => format!(
            "{provider} sedang bermasalah (HTTP {status}). Coba lagi beberapa saat lagi."
        ),
        _ => format!("{provider} API error {status}.{detail}"),
    };
    Error::msg(message)
}

fn backoff(attempt: u32, retry_after: Option<&str>) -> Duration {
    if let Some(seconds) = retry_after.and_then(|value| value.trim().parse::<u64>().ok()) {
        return Duration::from_millis((seconds.min(8)) * 1000);
    }
    let base = 800u64 * (1 << attempt.min(3));
    Duration::from_millis(base.min(8_000) + jitter_ms(300))
}

/// Send a request, retrying transient failures. The closure is called again for
/// every attempt because `RequestBuilder` is consumed by `send`.
pub async fn send_with_retry(
    provider: &str,
    build: impl Fn() -> RequestBuilder,
) -> Result<Response> {
    let mut last_error: Option<Error> = None;

    for attempt in 0..MAX_ATTEMPTS {
        match build().send().await {
            Ok(response) => {
                let status = response.status();
                if status.is_success() {
                    return Ok(response);
                }
                if is_retryable_status(status.as_u16()) && attempt + 1 < MAX_ATTEMPTS {
                    let retry_after = response
                        .headers()
                        .get("retry-after")
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_string);
                    // Drain the body so the connection can be reused for the retry.
                    let _ = response.bytes().await;
                    last_error = Some(response_error(provider, status.as_u16(), ""));
                    tokio::time::sleep(backoff(attempt, retry_after.as_deref())).await;
                    continue;
                }
                let body = response.text().await.unwrap_or_default();
                return Err(response_error(provider, status.as_u16(), &body));
            }
            Err(error) => {
                let retryable = error.is_timeout()
                    || error.is_connect()
                    || error.is_body()
                    || error.is_decode()
                    || is_retryable_message(&error.to_string());

                if retryable && attempt + 1 < MAX_ATTEMPTS {
                    tracing::warn!(?error, attempt, "retrying provider request");
                    last_error = Some(Error::Http(error));
                    tokio::time::sleep(backoff(attempt, None)).await;
                    continue;
                }
                return Err(Error::Http(error));
            }
        }
    }

    Err(last_error.unwrap_or_else(|| Error::msg("request failed after retries")))
}

#[cfg(test)]
mod tests {
    use super::response_error;

    #[test]
    fn maps_provider_http_errors_to_actionable_messages() {
        assert!(response_error("opencode", 401, "")
            .to_string()
            .contains("tidak valid"));
        assert!(
            response_error("openai", 404, r#"{"error":"model not found"}"#)
                .to_string()
                .contains("Model tidak ditemukan")
        );
        assert!(response_error("gemini", 404, "{}")
            .to_string()
            .contains("Endpoint"));
        assert!(response_error("openrouter", 429, "")
            .to_string()
            .contains("rate limit"));
        assert!(response_error("anthropic", 503, "")
            .to_string()
            .contains("bermasalah"));
        assert!(response_error("ollama", 400, "bad request")
            .to_string()
            .contains("HTTP 400"));
    }
}
