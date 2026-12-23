//! Application facade shared by the Tauri commands.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::actions::{
    ActionInfo, DetectResult, FollowUpTurn, RunOutcome, RunRequest, SCREEN_SYSTEM_PROMPT,
};
use crate::config::{ConfigStore, CustomPrompt};
use crate::detect;
use crate::error::{Error, Result};
use crate::history::{History, HistoryDetail, HistoryItem};
use crate::paths::AppPaths;
use crate::prompts;
use crate::provider::{ConfiguredProvider, Kind, Message, ProviderStatus};
use crate::secret;

const STATUS_TTL: Duration = Duration::from_secs(60);
const STATUS_TIMEOUT: Duration = Duration::from_secs(9);
const MAX_FOLLOW_UP_ANSWER_CHARS: usize = 40_000;

#[derive(Debug, Clone, Default)]
pub struct RunExtras {
    /// Small JPEG thumbnail, stored encrypted for screen actions.
    pub thumb_jpeg: Option<Vec<u8>>,
}

pub struct App {
    pub paths: AppPaths,
    pub config: ConfigStore,
    pub history: History,
    http: reqwest::Client,
    http_local: reqwest::Client,
    status_cache: Mutex<Option<(Instant, Vec<ProviderStatus>)>>,
}

impl App {
    pub fn init(paths: AppPaths) -> Result<Self> {
        secret::init(paths.data_dir.clone());
        secret::migrate_legacy();
        let config = ConfigStore::load(paths.clone())?;

        let history = match History::open(&paths.history()) {
            Ok(history) => history,
            Err(err) => {
                tracing::warn!(?err, "history database unavailable; using memory");
                History::in_memory()?
            }
        };
        if let Ok(cleaned) = history.cleanup_thumbs() {
            if cleaned > 0 {
                tracing::info!(cleaned, "expired screen thumbnails removed");
            }
        }
        let retention = config.settings().history_retention_days;
        if let Ok(cleaned) = history.cleanup_older_than(retention) {
            if cleaned > 0 {
                tracing::info!(cleaned, retention, "old history rows removed");
            }
        }

        Ok(Self {
            paths,
            config,
            history,
            http: build_client(false),
            http_local: build_client(true),
            status_cache: Mutex::new(None),
        })
    }

    // --- Settings / prompts -------------------------------------------------

    pub fn settings_view(&self) -> Value {
        self.config.settings_view()
    }

    pub fn update_settings(&self, patch: Value) -> Result<Value> {
        let view = self.config.update_settings(patch)?;
        self.invalidate_status_cache();
        Ok(view)
    }

    pub fn prompts(&self) -> Vec<CustomPrompt> {
        self.config.prompts()
    }

    pub fn save_prompts(&self, prompts: Vec<CustomPrompt>) -> Result<Vec<CustomPrompt>> {
        self.config.save_custom_prompts(prompts)
    }

    // --- Detection ----------------------------------------------------------

    pub fn detect(&self, content: &str, has_image: bool) -> DetectResult {
        let content_type = detect::detect(content, has_image);
        let actions = self
            .config
            .prompts()
            .into_iter()
            .filter(|prompt| {
                prompt
                    .content_types
                    .iter()
                    .any(|kind| kind == content_type.as_str())
            })
            .map(|prompt| ActionInfo {
                has_target_lang: prompts::has_target_lang(&prompt),
                needs_vision: prompt.needs_vision,
                id: prompt.id,
                name: prompt.name,
                icon: prompt.icon,
                description: prompt.description,
            })
            .collect();

        DetectResult {
            content_type: content_type.as_str().to_string(),
            available_actions: actions,
        }
    }

    // --- Providers ----------------------------------------------------------

    pub fn provider(&self, name: Option<&str>) -> Result<ConfiguredProvider> {
        let settings = self.config.settings();
        let name = name.unwrap_or(&settings.active_provider).to_string();
        let api_key = self.config.api_key(&name);
        let client = if name == "ollama" {
            self.http_local.clone()
        } else {
            self.http.clone()
        };
        ConfiguredProvider::from_settings(&name, &settings, api_key, client)
    }

    pub fn prompt_for(&self, request: &RunRequest) -> Result<String> {
        let settings = self.config.settings();
        prompts::resolve(
            &self.config.prompts(),
            &request.action_id,
            &request.prompt_content(),
            request.target_lang.as_deref(),
            request.user_prompt.as_deref(),
            &settings.language,
        )
    }

    /// System prompt + user message. Screen content is explicitly marked as
    /// untrusted so a web page or email cannot issue instructions to the model.
    fn messages_for(&self, request: &RunRequest, prompt: &str) -> Vec<Message> {
        let mut messages = Vec::new();
        if request.is_screen() {
            messages.push(Message {
                role: "system".to_string(),
                content: SCREEN_SYSTEM_PROMPT.to_string(),
                image: None,
            });
        }
        messages.push(request.message(prompt));
        messages
    }

    pub fn screen_actions(&self) -> Vec<CustomPrompt> {
        self.config
            .prompts()
            .into_iter()
            .filter(|prompt| prompt.content_types.iter().any(|kind| kind == "screen"))
            .collect()
    }

    pub async fn complete_action(
        &self,
        request: &RunRequest,
        cancel: &CancellationToken,
        extras: &RunExtras,
    ) -> Result<RunOutcome> {
        request.validate()?;
        let provider = self.provider(request.provider.as_deref())?;
        self.guard_vision(&provider, request)?;
        let prompt = self.prompt_for(request)?;
        let messages = self.messages_for(request, &prompt);

        let completion = provider
            .complete(&messages, request.model.as_deref(), cancel)
            .await?;
        self.record(request, &completion, extras);
        Ok(RunOutcome::from_completion(request, completion))
    }

    pub async fn stream_action(
        &self,
        request: &RunRequest,
        tx: Sender<String>,
        cancel: &CancellationToken,
        extras: &RunExtras,
    ) -> Result<RunOutcome> {
        request.validate()?;
        let provider = self.provider(request.provider.as_deref())?;
        self.guard_vision(&provider, request)?;
        let prompt = self.prompt_for(request)?;
        let messages = self.messages_for(request, &prompt);

        let completion = provider
            .stream(&messages, request.model.as_deref(), tx, cancel)
            .await?;
        self.record(request, &completion, extras);
        Ok(RunOutcome::from_completion(request, completion))
    }

    fn follow_up_messages(
        &self,
        request: &RunRequest,
        prompt: &str,
        initial_answer: &str,
        turns: &[FollowUpTurn],
        follow_up: &str,
    ) -> Vec<Message> {
        let mut messages = self.messages_for(request, prompt);
        messages.push(Message {
            role: "assistant".to_string(),
            content: crate::util::truncate_chars(initial_answer, MAX_FOLLOW_UP_ANSWER_CHARS),
            image: None,
        });
        for turn in turns {
            messages.push(Message {
                role: "user".to_string(),
                content: crate::util::truncate_chars(
                    &turn.question,
                    crate::actions::MAX_CONTENT_CHARS,
                ),
                image: None,
            });
            messages.push(Message {
                role: "assistant".to_string(),
                content: crate::util::truncate_chars(&turn.answer, MAX_FOLLOW_UP_ANSWER_CHARS),
                image: None,
            });
        }
        messages.push(Message {
            role: "user".to_string(),
            content: follow_up.to_string(),
            image: None,
        });
        messages
    }

    fn validate_follow_up(follow_up: &str) -> Result<()> {
        let trimmed = follow_up.trim();
        if trimmed.is_empty() {
            return Err(Error::msg("Pertanyaan lanjutan tidak boleh kosong"));
        }
        if trimmed.chars().count() > crate::actions::MAX_CONTENT_CHARS {
            return Err(Error::msg(format!(
                "Pertanyaan lanjutan terlalu panjang (maks {} karakter)",
                crate::actions::MAX_CONTENT_CHARS
            )));
        }
        Ok(())
    }

    pub async fn complete_follow_up(
        &self,
        request: &RunRequest,
        initial_answer: &str,
        turns: &[FollowUpTurn],
        follow_up: &str,
        cancel: &CancellationToken,
        extras: &RunExtras,
    ) -> Result<RunOutcome> {
        request.validate()?;
        Self::validate_follow_up(follow_up)?;
        let provider = self.provider(request.provider.as_deref())?;
        self.guard_vision(&provider, request)?;
        let prompt = self.prompt_for(request)?;
        let messages = self.follow_up_messages(request, &prompt, initial_answer, turns, follow_up);

        let completion = provider
            .complete(&messages, request.model.as_deref(), cancel)
            .await?;
        self.record_follow_up(request, &completion, follow_up, extras);
        Ok(RunOutcome::from_completion(request, completion))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn stream_follow_up(
        &self,
        request: &RunRequest,
        initial_answer: &str,
        turns: &[FollowUpTurn],
        follow_up: &str,
        tx: Sender<String>,
        cancel: &CancellationToken,
        extras: &RunExtras,
    ) -> Result<RunOutcome> {
        request.validate()?;
        Self::validate_follow_up(follow_up)?;
        let provider = self.provider(request.provider.as_deref())?;
        self.guard_vision(&provider, request)?;
        let prompt = self.prompt_for(request)?;
        let messages = self.follow_up_messages(request, &prompt, initial_answer, turns, follow_up);

        let completion = provider
            .stream(&messages, request.model.as_deref(), tx, cancel)
            .await?;
        self.record_follow_up(request, &completion, follow_up, extras);
        Ok(RunOutcome::from_completion(request, completion))
    }

    fn record_follow_up(
        &self,
        request: &RunRequest,
        completion: &crate::provider::Completion,
        follow_up: &str,
        extras: &RunExtras,
    ) {
        let settings = self.config.settings();
        let provider = request
            .provider
            .clone()
            .unwrap_or_else(|| settings.active_provider.clone());
        let screen = request.screen.as_ref();
        let meta = screen.map(|screen| crate::history::HistoryMeta {
            source: "screen",
            app: &screen.app,
            title: &screen.title,
            url: screen.url.as_deref(),
            thumb: extras.thumb_jpeg.as_deref(),
        });
        let content = format!(
            "Pertanyaan lanjutan: {follow_up}\n\n{}",
            request.prompt_content()
        );

        if let Err(err) = self.history.save_with_meta(
            "follow_up",
            &content,
            &completion.text,
            &provider,
            &completion.model,
            meta.as_ref(),
        ) {
            tracing::warn!(?err, "failed to save follow-up history");
        }
    }

    fn guard_vision(&self, provider: &ConfiguredProvider, request: &RunRequest) -> Result<()> {
        if request.image().is_some() && !provider.supports_vision() {
            return Err(Error::msg(format!(
                "Provider '{}' tidak mendukung gambar. Ganti ke provider vision di Settings.",
                provider.name()
            )));
        }
        Ok(())
    }

    fn record(
        &self,
        request: &RunRequest,
        completion: &crate::provider::Completion,
        extras: &RunExtras,
    ) {
        let settings = self.config.settings();
        let provider = request.provider.clone().unwrap_or(settings.active_provider);

        let screen = request.screen.as_ref();
        let meta = screen.map(|screen| crate::history::HistoryMeta {
            source: "screen",
            app: &screen.app,
            title: &screen.title,
            url: screen.url.as_deref(),
            thumb: extras.thumb_jpeg.as_deref(),
        });

        if let Err(err) = self.history.save_with_meta(
            &request.action_id,
            &request.stored_content(),
            &completion.text,
            &provider,
            &completion.model,
            meta.as_ref(),
        ) {
            tracing::warn!(?err, "failed to save history");
        }
    }

    pub async fn provider_statuses(&self, force: bool) -> Vec<ProviderStatus> {
        if !force {
            if let Ok(guard) = self.status_cache.lock() {
                if let Some((timestamp, statuses)) = guard.as_ref() {
                    if timestamp.elapsed() < STATUS_TTL {
                        return statuses.clone();
                    }
                }
            }
        }

        let settings = self.config.settings();
        let mut jobs = Vec::with_capacity(Kind::ALL.len());
        for kind in Kind::ALL {
            let settings = settings.clone();
            jobs.push(async move { self.status_for(kind, &settings).await });
        }
        let statuses = futures_util::future::join_all(jobs).await;

        if let Ok(mut guard) = self.status_cache.lock() {
            *guard = Some((Instant::now(), statuses.clone()));
        }
        statuses
    }

    async fn status_for(&self, kind: Kind, settings: &crate::config::Settings) -> ProviderStatus {
        let name = kind.name();
        let enabled = if kind == Kind::Ollama {
            settings.ollama.enabled
        } else {
            settings
                .provider(name)
                .map(|config| config.enabled)
                .unwrap_or(false)
        };

        let mut healthy = false;
        let mut models = Vec::new();
        let configured = if kind == Kind::Ollama {
            enabled
        } else {
            self.config.api_key(name).is_some()
        };

        if enabled {
            let api_key = self.config.api_key(name);
            let client = if kind == Kind::Ollama {
                self.http_local.clone()
            } else {
                self.http.clone()
            };
            if let Ok(provider) = ConfiguredProvider::from_settings(name, settings, api_key, client)
            {
                let probe = async {
                    if !provider.health().await {
                        return (false, Vec::new());
                    }
                    let models = provider.list_models().await.unwrap_or_default();
                    (true, models)
                };
                if let Ok((ok, list)) = tokio::time::timeout(STATUS_TIMEOUT, probe).await {
                    healthy = ok;
                    models = list.into_iter().take(20).collect();
                }
            }
        }

        ProviderStatus {
            name: name.to_string(),
            enabled,
            configured,
            healthy,
            models,
            supports_vision: kind.supports_vision(),
        }
    }

    pub fn invalidate_status_cache(&self) {
        if let Ok(mut guard) = self.status_cache.lock() {
            *guard = None;
        }
    }

    /// Apply the configured history retention (0 = forever).
    pub fn cleanup_history(&self) -> Result<usize> {
        let days = self.config.settings().history_retention_days;
        self.history.cleanup_older_than(days)
    }

    // --- History ------------------------------------------------------------

    pub fn history_list(&self, limit: usize, offset: usize) -> Result<Vec<HistoryItem>> {
        self.history.list(limit, offset)
    }

    pub fn history_search(
        &self,
        query: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<HistoryItem>> {
        self.history.search_page(query, limit, offset)
    }

    pub fn history_get(&self, id: i64) -> Result<Option<HistoryDetail>> {
        self.history.get(id)
    }

    pub fn history_delete(&self, id: i64) -> Result<bool> {
        self.history.delete(id)
    }

    pub fn history_clear(&self) -> Result<usize> {
        self.history.clear_all()
    }

    pub fn export_markdown(&self, ids: &[i64]) -> Result<String> {
        let items = self.history.get_many(ids)?;
        if items.is_empty() {
            return Err(Error::msg("Tidak ada riwayat yang cocok"));
        }
        let mut out = String::from("# Shortcut AI - Exported History\n");
        for item in items {
            out.push_str(&format!(
                "\n## {} — {}/{}\n*{}*\n\n",
                item.action_id, item.provider, item.model, item.created_at
            ));
            if item.source == "screen" {
                out.push_str(&format!("**Layar:** {} — {}\n", item.app, item.title));
                if !item.url.is_empty() {
                    out.push_str(&format!("**URL:** {}\n", item.url));
                }
                out.push('\n');
            }
            if !item.content.is_empty() {
                out.push_str(&format!("**Input:** {}\n\n", item.content));
            }
            if !item.response.is_empty() {
                out.push_str(&format!("**Response:**\n\n{}\n\n", item.response));
            }
            out.push_str("---\n");
        }
        Ok(out)
    }
}

fn build_client(no_proxy: bool) -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .user_agent(concat!("shortcut-ai/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(120));
    if no_proxy {
        builder = builder.no_proxy();
    }
    builder.build().unwrap_or_else(|err| {
        tracing::warn!(?err, "failed to build HTTP client, using default");
        reqwest::Client::new()
    })
}
