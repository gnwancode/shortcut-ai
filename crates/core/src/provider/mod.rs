//! AI provider abstraction.
//!
//! Four wire protocols cover the five configured providers: OpenAI-compatible
//! (OpenAI + OpenRouter), Anthropic, Gemini and Ollama. Everything is plain
//! HTTP so no vendor SDK is needed in the binary.

pub mod anthropic;
pub mod gemini;
pub mod ollama;
pub mod openai;

use serde::Serialize;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::config::{ProviderConfig, Settings};
use crate::error::{Error, Result};

pub const MAX_TOKENS: u32 = 2048;
pub const TEMPERATURE: f32 = 0.7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ollama,
    OpenAI,
    Gemini,
    Anthropic,
    OpenRouter,
    OpenCode,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Ollama,
        Kind::OpenAI,
        Kind::Gemini,
        Kind::Anthropic,
        Kind::OpenRouter,
        Kind::OpenCode,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Ollama => "ollama",
            Kind::OpenAI => "openai",
            Kind::Gemini => "gemini",
            Kind::Anthropic => "anthropic",
            Kind::OpenRouter => "openrouter",
            Kind::OpenCode => "opencode",
        }
    }

    pub fn display(self) -> &'static str {
        match self {
            Kind::Ollama => "Ollama",
            Kind::OpenAI => "OpenAI",
            Kind::Gemini => "Gemini",
            Kind::Anthropic => "Anthropic",
            Kind::OpenRouter => "OpenRouter",
            Kind::OpenCode => "OpenCode Go",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "ollama" => Some(Kind::Ollama),
            "openai" => Some(Kind::OpenAI),
            "gemini" => Some(Kind::Gemini),
            "anthropic" => Some(Kind::Anthropic),
            "openrouter" => Some(Kind::OpenRouter),
            "opencode" => Some(Kind::OpenCode),
            _ => None,
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            Kind::Ollama => "http://localhost:11434",
            Kind::OpenAI => "https://api.openai.com/v1",
            Kind::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Kind::Anthropic => "https://api.anthropic.com/v1",
            Kind::OpenRouter => "https://openrouter.ai/api/v1",
            Kind::OpenCode => "https://opencode.ai/zen/go/v1",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Kind::Ollama => "llama3.2",
            Kind::OpenAI => "gpt-4o-mini",
            Kind::Gemini => "gemini-2.5-flash",
            Kind::Anthropic => "claude-haiku-5-5",
            Kind::OpenRouter => "meta-llama/llama-3.3-70b-instruct",
            Kind::OpenCode => "claude-haiku-5-5",
        }
    }

    pub fn supports_vision(self) -> bool {
        // Ollama depends on the pulled model; like the Python backend we allow
        // the request and let Ollama report a missing vision projector.
        true
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct ImageAttachment {
    pub base64: String,
    pub mime: String,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub role: String,
    pub content: String,
    pub image: Option<ImageAttachment>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Completion {
    pub text: String,
    pub model: String,
    pub provider: String,
    pub usage: Option<Usage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderStatus {
    pub name: String,
    pub enabled: bool,
    pub configured: bool,
    pub healthy: bool,
    pub models: Vec<String>,
    pub supports_vision: bool,
}

#[derive(Debug, Clone)]
pub struct ConfiguredProvider {
    pub kind: Kind,
    pub api_key: Option<String>,
    pub base_url: String,
    pub default_model: String,
    pub client: reqwest::Client,
}

impl ConfiguredProvider {
    pub fn from_settings(
        name: &str,
        settings: &Settings,
        api_key: Option<String>,
        client: reqwest::Client,
    ) -> Result<Self> {
        let kind =
            Kind::from_name(name).ok_or_else(|| Error::msg(format!("Unknown provider: {name}")))?;

        if kind == Kind::Ollama {
            if !settings.ollama.enabled {
                return Err(Error::msg(
                    "Ollama is disabled. Enable it in Settings > AI Providers.",
                ));
            }
            return Ok(Self {
                kind,
                api_key: None,
                base_url: settings.ollama.base_url.trim_end_matches('/').to_string(),
                default_model: if settings.ollama.default_model.trim().is_empty() {
                    kind.default_model().to_string()
                } else {
                    settings.ollama.default_model.clone()
                },
                client,
            });
        }

        let config = settings.provider(name).cloned().unwrap_or_default();
        let display = kind.display();

        if !config.enabled {
            return Err(Error::msg(format!(
                "{display} is disabled. Enable it in Settings > AI Providers."
            )));
        }

        let key = api_key
            .filter(|key| !key.trim().is_empty())
            .ok_or_else(|| {
                Error::msg(format!(
                    "{display} API key not configured. Go to Settings > AI Providers."
                ))
            })?;

        Ok(Self {
            kind,
            api_key: Some(key),
            base_url: normalized_base_url(kind, &config),
            default_model: config
                .default_model
                .filter(|model| !model.trim().is_empty())
                .unwrap_or_else(|| kind.default_model().to_string()),
            client,
        })
    }

    pub fn name(&self) -> &'static str {
        self.kind.name()
    }

    pub fn supports_vision(&self) -> bool {
        self.kind.supports_vision()
    }

    pub fn model(&self, model: Option<&str>) -> String {
        model
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| self.default_model.clone())
    }

    pub async fn complete(
        &self,
        messages: &[Message],
        model: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Completion> {
        let model = self.model(model);
        match self.kind {
            Kind::Ollama => ollama::complete(self, messages, &model, cancel).await,
            Kind::Anthropic => anthropic::complete(self, messages, &model, cancel).await,
            Kind::Gemini => gemini::complete(self, messages, &model, cancel).await,
            Kind::OpenAI | Kind::OpenRouter | Kind::OpenCode => {
                openai::complete(self, messages, &model, cancel).await
            }
        }
    }

    pub async fn stream(
        &self,
        messages: &[Message],
        model: Option<&str>,
        tx: Sender<String>,
        cancel: &CancellationToken,
    ) -> Result<Completion> {
        let model = self.model(model);
        match self.kind {
            Kind::Ollama => ollama::stream(self, messages, &model, tx, cancel).await,
            Kind::Anthropic => anthropic::stream(self, messages, &model, tx, cancel).await,
            Kind::Gemini => gemini::stream(self, messages, &model, tx, cancel).await,
            Kind::OpenAI | Kind::OpenRouter | Kind::OpenCode => {
                openai::stream(self, messages, &model, tx, cancel).await
            }
        }
    }

    pub async fn list_models(&self) -> Result<Vec<String>> {
        match self.kind {
            Kind::Ollama => ollama::list_models(self).await,
            Kind::Anthropic => anthropic::list_models(self).await,
            Kind::Gemini => gemini::list_models(self).await,
            Kind::OpenAI | Kind::OpenRouter | Kind::OpenCode => openai::list_models(self).await,
        }
    }

    pub async fn health(&self) -> bool {
        self.probe().await.0
    }

    /// Single-request reachability + model list probe.
    pub async fn probe(&self) -> (bool, Vec<String>) {
        match self.kind {
            Kind::Ollama => ollama::probe(self).await,
            Kind::Anthropic => anthropic::probe(self).await,
            Kind::Gemini => gemini::probe(self).await,
            Kind::OpenAI | Kind::OpenRouter | Kind::OpenCode => openai::probe(self).await,
        }
    }

    pub(crate) fn key(&self) -> &str {
        self.api_key.as_deref().unwrap_or_default()
    }
}

fn normalized_base_url(kind: Kind, config: &ProviderConfig) -> String {
    let default = kind.default_base_url();
    config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default)
        .trim_end_matches('/')
        .to_string()
}

pub(crate) async fn send_chunk(tx: &Sender<String>, text: impl Into<String>) -> Result<()> {
    tx.send(text.into())
        .await
        .map_err(|_| Error::msg("cancelled"))
}
