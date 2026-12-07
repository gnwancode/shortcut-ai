//! Settings and custom prompt persistence.
//!
//! The on-disk shape is byte-compatible with the Python backend, so migrating
//! users keep their configuration. API keys are never written to disk: they go
//! to the Windows Credential Manager and `config.json` only stores a marker.

use std::fs;
use std::path::Path;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::prompts::default_prompts;
use crate::secret;
use crate::util::atomic_write_json;

pub const API_KEY_PLACEHOLDER: &str = "[stored-in-credential-manager]";
pub const PROVIDER_NAMES: [&str; 5] = ["openai", "gemini", "anthropic", "openrouter", "opencode"];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProviderConfig {
    pub enabled: bool,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub default_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OllamaConfig {
    pub enabled: bool,
    pub base_url: String,
    pub default_model: String,
}

impl Default for OllamaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            base_url: "http://localhost:11434".to_string(),
            default_model: "llama3.2".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey: String,
    pub language: String,
    pub ollama: OllamaConfig,
    pub openai: ProviderConfig,
    pub gemini: ProviderConfig,
    pub anthropic: ProviderConfig,
    pub openrouter: ProviderConfig,
    pub opencode: ProviderConfig,
    pub active_provider: String,
    pub stream_responses: bool,
    pub auto_paste: bool,
    pub onboarded: bool,
    pub history_retention_days: u32,
    pub clear_history_on_exit: bool,
    pub screen_hotkey: String,
    pub screen_enabled: bool,
    pub store_screen_thumb: bool,
    pub redact_sensitive: bool,
    pub screen_denylist: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "CommandOrControl+Shift+Q".to_string(),
            language: "id".to_string(),
            ollama: OllamaConfig::default(),
            openai: ProviderConfig {
                enabled: false,
                api_key: None,
                base_url: None,
                default_model: Some("gpt-4o-mini".to_string()),
            },
            gemini: ProviderConfig {
                enabled: false,
                api_key: None,
                base_url: None,
                default_model: Some("gemini-2.5-flash".to_string()),
            },
            anthropic: ProviderConfig {
                enabled: false,
                api_key: None,
                base_url: None,
                default_model: Some("claude-sonnet-4-20250514".to_string()),
            },
            openrouter: ProviderConfig {
                enabled: false,
                api_key: None,
                base_url: Some("https://openrouter.ai/api/v1".to_string()),
                default_model: Some("meta-llama/llama-3.3-70b-instruct".to_string()),
            },
            opencode: ProviderConfig {
                enabled: false,
                api_key: None,
                base_url: Some("https://opencode.ai/zen/go/v1".to_string()),
                default_model: Some("claude-haiku-5-5".to_string()),
            },
            active_provider: "ollama".to_string(),
            stream_responses: true,
            auto_paste: false,
            onboarded: false,
            history_retention_days: 0,
            clear_history_on_exit: false,
            screen_hotkey: "CommandOrControl+Shift+S".to_string(),
            screen_enabled: true,
            store_screen_thumb: true,
            redact_sensitive: true,
            screen_denylist: Vec::new(),
        }
    }
}

impl Settings {
    pub fn provider(&self, name: &str) -> Option<&ProviderConfig> {
        match name {
            "openai" => Some(&self.openai),
            "gemini" => Some(&self.gemini),
            "anthropic" => Some(&self.anthropic),
            "openrouter" => Some(&self.openrouter),
            "opencode" => Some(&self.opencode),
            _ => None,
        }
    }

    pub fn provider_mut(&mut self, name: &str) -> Option<&mut ProviderConfig> {
        match name {
            "openai" => Some(&mut self.openai),
            "gemini" => Some(&mut self.gemini),
            "anthropic" => Some(&mut self.anthropic),
            "openrouter" => Some(&mut self.openrouter),
            "opencode" => Some(&mut self.opencode),
            _ => None,
        }
    }

    /// Ollama shares the provider surface but has its own config block.
    pub fn ollama_as_provider(&self) -> ProviderConfig {
        ProviderConfig {
            enabled: self.ollama.enabled,
            api_key: None,
            base_url: Some(self.ollama.base_url.clone()),
            default_model: Some(self.ollama.default_model.clone()),
        }
    }

    pub fn is_known_provider(name: &str) -> bool {
        name == "ollama" || PROVIDER_NAMES.contains(&name)
    }

    /// Settings as sent to the renderer: real secrets replaced by a mask.
    pub fn to_view(&self) -> Value {
        let mut value = serde_json::to_value(self).unwrap_or_else(|_| json!({}));
        if let Some(object) = value.as_object_mut() {
            for name in PROVIDER_NAMES {
                if let Some(provider) = object.get_mut(name).and_then(Value::as_object_mut) {
                    let masked = provider
                        .get("api_key")
                        .and_then(Value::as_str)
                        .filter(|key| !key.is_empty())
                        .map(mask_api_key)
                        .map(Value::String)
                        .unwrap_or(Value::Null);
                    provider.insert("api_key".to_string(), masked);
                }
            }
        }
        value
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomPrompt {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub prompt_template: String,
    pub description: String,
    pub content_types: Vec<String>,
    /// The action is much better with a screenshot (layout, charts, UI review).
    #[serde(default)]
    pub needs_vision: bool,
}

impl Default for CustomPrompt {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            icon: "💬".to_string(),
            prompt_template: String::new(),
            description: String::new(),
            content_types: vec!["text".to_string()],
            needs_vision: false,
        }
    }
}

impl CustomPrompt {
    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err(Error::msg("ID prompt wajib diisi"));
        }
        if self.id.len() > 64
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(Error::msg(
                "Prompt id must be 1-64 characters: lowercase letters, digits, '-' or '_'",
            ));
        }
        if self.name.trim().is_empty() {
            return Err(Error::msg("Nama prompt wajib diisi"));
        }
        if self.prompt_template.trim().is_empty() {
            return Err(Error::msg("Template prompt wajib diisi"));
        }
        if self.content_types.is_empty() {
            return Err(Error::msg("Pilih minimal satu tipe konten"));
        }
        Ok(())
    }
}

pub struct ConfigStore {
    paths: AppPaths,
    settings: RwLock<Settings>,
    prompts: RwLock<Vec<CustomPrompt>>,
}

impl ConfigStore {
    pub fn load(paths: AppPaths) -> Result<Self> {
        let (settings, migrated) = load_settings(&paths);
        let prompts = load_prompts(&paths);

        let store = Self {
            paths,
            settings: RwLock::new(settings),
            prompts: RwLock::new(prompts),
        };

        // Rewrite the file once so plaintext keys move to the credential store
        // and the marker replaces them.
        if migrated {
            let _ = store.save();
        }
        Ok(store)
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    pub fn settings(&self) -> Settings {
        self.settings
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn settings_view(&self) -> Value {
        self.settings
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .to_view()
    }

    pub fn prompts(&self) -> Vec<CustomPrompt> {
        self.prompts
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Apply a JSON patch (deep-merged), validate, persist and return the view.
    pub fn update_settings(&self, patch: Value) -> Result<Value> {
        let Value::Object(patch) = patch else {
            return Err(Error::msg("Settings patch must be an object"));
        };
        if patch.is_empty() {
            return Ok(self.settings_view());
        }

        let mut patch = patch;
        // Never accept a masked key coming back from the UI.
        for name in PROVIDER_NAMES {
            if let Some(provider) = patch.get_mut(name).and_then(Value::as_object_mut) {
                if let Some(key) = provider.get("api_key").and_then(Value::as_str) {
                    if is_masked(key) || key == API_KEY_PLACEHOLDER {
                        provider.remove("api_key");
                    }
                }
            }
        }

        let mut merged = serde_json::to_value(self.settings())?;

        // Remember which providers the caller explicitly cleared. Only those may
        // lose their stored secret, and only after the new settings are saved.
        // Do not infer this from the merged settings: providers without a key
        // would look "cleared" on every unrelated update and wipe credentials
        // that simply were not loaded into this config instance.
        let cleared = cleared_providers(&patch);

        deep_merge(&mut merged, Value::Object(patch));

        let next: Settings = serde_json::from_value(merged)
            .map_err(|err| Error::msg(format!("Invalid settings: {err}")))?;

        if !Settings::is_known_provider(&next.active_provider) {
            return Err(Error::msg(format!(
                "Unknown provider: {}",
                next.active_provider
            )));
        }
        if next.hotkey.trim().is_empty() {
            return Err(Error::msg("Pintasan tidak boleh kosong"));
        }
        if next
            .screen_hotkey
            .trim()
            .eq_ignore_ascii_case(next.hotkey.trim())
        {
            return Err(Error::msg(
                "Hotkey layar harus berbeda dari hotkey clipboard",
            ));
        }

        {
            let mut guard = self
                .settings
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = next;
        }
        self.save()?;

        for name in cleared {
            let _ = secret::delete(&name);
        }

        Ok(self.settings_view())
    }

    pub fn save_custom_prompts(&self, prompts: Vec<CustomPrompt>) -> Result<Vec<CustomPrompt>> {
        for prompt in &prompts {
            prompt.validate()?;
        }
        atomic_write_json(&self.paths.prompts(), &prompts)?;
        let mut guard = self
            .prompts
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = prompts.clone();
        Ok(prompts)
    }

    /// Persist settings. Secrets go to the OS credential store, never the file.
    pub fn save(&self) -> Result<()> {
        let snapshot = self.settings();

        for name in PROVIDER_NAMES {
            if let Some(provider) = snapshot.provider(name) {
                if let Some(key) = provider.api_key.as_deref() {
                    if !key.trim().is_empty() && !is_masked(key) {
                        let _ = secret::write(name, key);
                    }
                }
            }
        }

        let mut file_repr = snapshot.clone();
        for name in PROVIDER_NAMES {
            if let Some(provider) = file_repr.provider_mut(name) {
                if provider
                    .api_key
                    .as_deref()
                    .map(|key| !key.trim().is_empty())
                    .unwrap_or(false)
                {
                    provider.api_key = Some(API_KEY_PLACEHOLDER.to_string());
                }
            }
        }

        atomic_write_json(&self.paths.config(), &file_repr)
    }

    /// Resolved API key for a provider (in-memory value wins over the store).
    pub fn api_key(&self, name: &str) -> Option<String> {
        let settings = self.settings();
        if name == "ollama" {
            return None;
        }
        let configured = settings.provider(name)?.api_key.clone();
        match configured {
            Some(key)
                if !key.trim().is_empty() && key != API_KEY_PLACEHOLDER && !is_masked(&key) =>
            {
                Some(key)
            }
            _ => secret::read(name),
        }
    }
}

/// Providers whose stored key the patch explicitly clears.
///
/// Only an explicit `null` or blank `api_key` counts; an absent field must
/// never delete a secret that this config instance merely failed to load.
fn cleared_providers(patch: &serde_json::Map<String, Value>) -> Vec<String> {
    PROVIDER_NAMES
        .iter()
        .filter(|name| {
            patch
                .get(**name)
                .and_then(Value::as_object)
                .and_then(|provider| provider.get("api_key"))
                .map(|value| {
                    value.is_null()
                        || value
                            .as_str()
                            .map(|key| key.trim().is_empty())
                            .unwrap_or(false)
                })
                .unwrap_or(false)
        })
        .map(|name| name.to_string())
        .collect()
}

fn load_settings(paths: &AppPaths) -> (Settings, bool) {
    let path = paths.config();
    if !path.exists() {
        return (Settings::default(), false);
    }

    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(err) => {
            tracing::warn!(?err, "could not read config.json, using defaults");
            return (Settings::default(), false);
        }
    };

    let settings: Settings = match serde_json::from_str(&raw) {
        Ok(settings) => settings,
        Err(err) => {
            tracing::warn!(?err, "config.json is invalid; keeping a .bak copy");
            let _ = fs::copy(&path, path.with_extension("json.bak"));
            return (Settings::default(), false);
        }
    };

    let mut settings = settings;
    let mut migrated = false;

    for name in PROVIDER_NAMES {
        let Some(provider) = settings.provider_mut(name) else {
            continue;
        };
        match provider.api_key.take() {
            Some(key) if key == API_KEY_PLACEHOLDER => {
                // Marker without a resolvable secret: try legacy Fernet store.
                provider.api_key = secret::read(name).or_else(|| {
                    let legacy = secret::read_legacy_fernet(paths, name);
                    if let Some(value) = &legacy {
                        let _ = secret::write(name, value);
                        migrated = true;
                    }
                    legacy
                });
            }
            Some(key) if !key.trim().is_empty() && !is_masked(&key) => {
                // Plaintext key from an old build: move it into the vault.
                let _ = secret::write(name, &key);
                provider.api_key = Some(key);
                migrated = true;
            }
            other => provider.api_key = other.filter(|key| !key.trim().is_empty()),
        }
    }

    // Anyone who already has a key should not see the first-run setup card.
    if !settings.onboarded {
        let has_key = PROVIDER_NAMES.iter().any(|name| {
            settings
                .provider(name)
                .and_then(|provider| provider.api_key.as_deref())
                .map(|key| !key.trim().is_empty() && key != API_KEY_PLACEHOLDER && !is_masked(key))
                .unwrap_or(false)
        });
        if has_key {
            settings.onboarded = true;
            migrated = true;
        }
    }

    (settings, migrated)
}

fn load_prompts(paths: &AppPaths) -> Vec<CustomPrompt> {
    let path = paths.prompts();
    if path.exists() {
        if let Ok(raw) = fs::read_to_string(&path) {
            match serde_json::from_str::<Vec<CustomPrompt>>(&raw) {
                Ok(mut prompts) if !prompts.is_empty() => {
                    let mut changed = false;
                    // v0.4: add the screen actions once for existing installs.
                    if !prompts
                        .iter()
                        .any(|prompt| prompt.content_types.iter().any(|kind| kind == "screen"))
                    {
                        for prompt in crate::prompts::screen_prompts() {
                            if !prompts.iter().any(|existing| existing.id == prompt.id) {
                                prompts.push(prompt);
                            }
                        }
                        changed = true;
                    }
                    // v0.7: add the screen translation action without
                    // re-adding actions the user deleted.
                    if !prompts.iter().any(|prompt| prompt.id == "screen_translate") {
                        if let Some(prompt) = crate::prompts::screen_prompts()
                            .into_iter()
                            .find(|prompt| prompt.id == "screen_translate")
                        {
                            prompts.push(prompt);
                            changed = true;
                        }
                    }
                    // v0.5: refresh two default descriptions, but never touch
                    // descriptions the user has customized.
                    for prompt in &mut prompts {
                        let new_description =
                            match (prompt.id.as_str(), prompt.description.as_str()) {
                                ("fix_writing", "Perbaiki grammar & profesional-kan") => {
                                    Some("Perbaiki tata bahasa dan buat lebih profesional")
                                }
                                ("ask_ai", "Tanya AI dengan prompt bebas") => {
                                    Some("Tanya AI dengan pertanyaan bebas")
                                }
                                _ => None,
                            };
                        if let Some(description) = new_description {
                            prompt.description = description.to_string();
                            changed = true;
                        }
                        if prompt.id == "screen_next" && prompt.name == "Langkah Berikutnya" {
                            prompt.name = "Saran Tindakan".to_string();
                            changed = true;
                        }
                    }
                    if changed {
                        let _ = atomic_write_json(&path, &prompts);
                    }
                    return prompts;
                }
                Ok(_) => {}
                Err(err) => tracing::warn!(?err, "custom_prompts.json is invalid; using defaults"),
            }
        }
    }
    let prompts = default_prompts();
    let _ = atomic_write_json(&path, &prompts);
    prompts
}

fn deep_merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (key, value) in patch_map {
                match base_map.get_mut(&key) {
                    Some(slot) => deep_merge(slot, value),
                    None => {
                        base_map.insert(key, value);
                    }
                }
            }
        }
        (slot, value) => *slot = value,
    }
}

pub fn mask_api_key(key: &str) -> String {
    let length = key.chars().count();
    if length == 0 {
        return String::new();
    }
    if length <= 8 {
        return "****".to_string();
    }
    let chars: Vec<char> = key.chars().collect();
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[length - 4..].iter().collect();
    format!("{head}{}{tail}", "•".repeat(length - 8))
}

pub fn is_masked(value: &str) -> bool {
    value.contains('•') || value.contains("****")
}

/// Convert a legacy `provider -> encrypted` map entry into a usable key.
pub fn legacy_key_map(path: &Path) -> Map<String, Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_python_shape() {
        let value = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(value["active_provider"], "ollama");
        assert_eq!(value["openai"]["default_model"], "gpt-4o-mini");
        assert_eq!(
            value["openrouter"]["base_url"],
            "https://openrouter.ai/api/v1"
        );
        assert_eq!(value["ollama"]["base_url"], "http://localhost:11434");
    }

    #[test]
    fn masking_never_leaks_middle() {
        let masked = mask_api_key("sk-1234567890abcdef");
        assert!(masked.starts_with("sk-1"));
        assert!(masked.ends_with("cdef"));
        assert!(!masked.contains("234567890"));
        assert_eq!(mask_api_key("short"), "****");
    }

    #[test]
    fn deep_merge_is_recursive() {
        let mut base = json!({"ollama": {"enabled": true, "base_url": "a"}});
        deep_merge(
            &mut base,
            json!({"ollama": {"base_url": "b"}, "language": "en"}),
        );
        assert_eq!(base["ollama"]["enabled"], true);
        assert_eq!(base["ollama"]["base_url"], "b");
        assert_eq!(base["language"], "en");
    }

    #[test]
    fn masked_keys_are_rejected_on_update() {
        let dir = std::env::temp_dir().join(format!("rc-config-{}", std::process::id()));
        let store = ConfigStore::load(AppPaths::with_data_dir(&dir).unwrap()).unwrap();
        let view = store
            .update_settings(json!({"openai": {"api_key": "sk-a••••••z"}}))
            .unwrap();
        assert!(view["openai"]["api_key"].is_null());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_explicit_clears_delete_secrets() {
        let cleared = |value: Value| cleared_providers(value.as_object().unwrap());
        // Unrelated updates must not look like a clear for every provider whose
        // key was not loaded into this config instance.
        assert!(cleared(json!({"screen_denylist": [], "hotkey": "x"})).is_empty());
        assert!(cleared(json!({"opencode": {"default_model": "m"}})).is_empty());
        assert_eq!(
            cleared(json!({"opencode": {"api_key": null}})),
            vec!["opencode".to_string()]
        );
        assert_eq!(
            cleared(json!({"openai": {"api_key": "   "}})),
            vec!["openai".to_string()]
        );
    }

    #[test]
    fn prompt_copy_migration_preserves_custom_descriptions() {
        let dir = std::env::temp_dir().join(format!("rc-prompts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let paths = AppPaths::with_data_dir(&dir).unwrap();
        let prompts = vec![
            CustomPrompt {
                id: "fix_writing".to_string(),
                name: "Perbaiki Tulisan".to_string(),
                description: "Perbaiki grammar & profesional-kan".to_string(),
                prompt_template: "{content}".to_string(),
                content_types: vec!["text".to_string()],
                ..CustomPrompt::default()
            },
            CustomPrompt {
                id: "ask_ai".to_string(),
                name: "Tanya AI".to_string(),
                description: "Deskripsi milik saya".to_string(),
                prompt_template: "{user_prompt}".to_string(),
                content_types: vec!["text".to_string()],
                ..CustomPrompt::default()
            },
            CustomPrompt {
                id: "screen_next".to_string(),
                name: "Langkah Berikutnya".to_string(),
                description: "Saran langkah selanjutnya".to_string(),
                prompt_template: "{content}".to_string(),
                content_types: vec!["text".to_string()],
                ..CustomPrompt::default()
            },
        ];
        atomic_write_json(&paths.prompts(), &prompts).unwrap();

        let loaded = load_prompts(&paths);
        let fix = loaded
            .iter()
            .find(|prompt| prompt.id == "fix_writing")
            .unwrap();
        let ask = loaded.iter().find(|prompt| prompt.id == "ask_ai").unwrap();
        assert_eq!(
            fix.description,
            "Perbaiki tata bahasa dan buat lebih profesional"
        );
        assert_eq!(ask.description, "Deskripsi milik saya");
        let next = loaded
            .iter()
            .find(|prompt| prompt.id == "screen_next")
            .unwrap();
        assert_eq!(next.name, "Saran Tindakan");
        assert!(loaded.iter().any(|prompt| prompt.id == "screen_explain"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
