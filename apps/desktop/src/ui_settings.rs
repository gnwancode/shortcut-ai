use std::collections::{HashMap, HashSet};

use egui::{Align, Color32, Key, Layout, RichText, Ui, ViewportCommand};
use shortcut_core::config::{CustomPrompt, Settings};
use shortcut_core::history::{HistoryDetail, HistoryItem};
use shortcut_core::provider::ProviderStatus;

use crate::app::DesktopApp;
use crate::theme;
use crate::ui_widgets;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Screen,
    Providers,
    Prompts,
    History,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyTarget {
    General,
    Screen,
}

pub struct ProviderForm {
    pub key_input: String,
    pub model_input: String,
    pub base_url: String,
}

pub struct PromptModal {
    pub editing_id: Option<String>,
    pub id: String,
    pub name: String,
    pub icon: String,
    pub description: String,
    pub template: String,
    pub ct_text: bool,
    pub ct_code: bool,
    pub ct_image: bool,
    pub ct_screen: bool,
    pub needs_vision: bool,
    pub error: Option<String>,
}

pub struct HistoryDetailState {
    pub detail: HistoryDetail,
    pub texture: Option<egui::TextureHandle>,
}

pub enum ConfirmAction {
    ClearProviderKey(&'static str),
    DeletePrompt(String, String),
    DeleteHistory(Vec<i64>),
    ClearHistory,
}

pub struct ConfirmDialog {
    pub message: String,
    pub confirm_label: String,
    pub action: ConfirmAction,
}

pub struct SettingsState {
    pub open: bool,
    pub needs_place: bool,
    pub needs_focus: bool,
    pub section: SettingsSection,
    pub settings: Settings,
    pub forms: HashMap<&'static str, ProviderForm>,
    pub providers_status: Vec<ProviderStatus>,
    pub providers_loading: bool,
    pub prompts: Vec<CustomPrompt>,
    pub prompt_modal: Option<PromptModal>,
    pub history_items: Vec<HistoryItem>,
    pub search_input: String,
    pub history_query: String,
    pub history_offset: usize,
    pub history_has_more: bool,
    pub history_selected: HashSet<i64>,
    pub history_error: Option<String>,
    pub history_detail: Option<HistoryDetailState>,
    pub denylist_text: String,
    pub denylist_dirty: bool,
    pub capturing_hotkey: Option<HotkeyTarget>,
    pub update_status: String,
    pub update_progress: Option<f32>,
    pub update_busy: bool,
    pub update_available: Option<crate::update::UpdateInfo>,
    pub pending_rerun: Option<(shortcut_core::actions::RunRequest, String, String)>,
    pub confirm: Option<ConfirmDialog>,
}

pub const PROVIDER_ORDER: [&str; 6] = [
    "ollama",
    "openai",
    "gemini",
    "anthropic",
    "openrouter",
    "opencode",
];

const PROVIDER_LABELS: [(&str, &str, &str); 6] = [
    ("ollama", "Ollama", "Lokal · gratis"),
    ("openai", "OpenAI", "Cloud · kunci API sendiri"),
    ("gemini", "Google Gemini", "Cloud · kunci API sendiri"),
    ("anthropic", "Anthropic", "Cloud · kunci API sendiri"),
    (
        "openrouter",
        "OpenRouter",
        "Cloud · kunci API sendiri · ratusan model",
    ),
    (
        "opencode",
        "OpenCode Go",
        "Cloud · kunci API sendiri · vision",
    ),
];

const PROVIDER_DEFAULTS: [(&str, &str); 5] = [
    ("openai", "gpt-4o-mini"),
    ("gemini", "gemini-2.5-flash"),
    ("anthropic", "claude-haiku-5-5"),
    ("openrouter", "meta-llama/llama-3.3-70b-instruct"),
    ("opencode", "claude-haiku-5-5"),
];

fn theme_label(mode: &str) -> &'static str {
    match mode {
        "light" => "Terang",
        "system" => "Ikuti Sistem",
        _ => "Gelap Lembut",
    }
}

fn provider_label(name: &'static str) -> (&'static str, &'static str) {
    PROVIDER_LABELS
        .iter()
        .find(|(id, _, _)| *id == name)
        .map(|(_, label, desc)| (*label, *desc))
        .unwrap_or((name, ""))
}

fn provider_initials(name: &str) -> &'static str {
    match name {
        "ollama" => "OL",
        "openai" => "OA",
        "gemini" => "GM",
        "anthropic" => "AN",
        "openrouter" => "OR",
        "opencode" => "OC",
        _ => "AI",
    }
}

fn provider_default(name: &str) -> &'static str {
    PROVIDER_DEFAULTS
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, model)| *model)
        .unwrap_or("")
}

fn mask_key(key: &str) -> String {
    shortcut_core::config::mask_api_key(key)
}

fn provider_default_base(name: &str) -> &'static str {
    match name {
        "openai" => "https://api.openai.com/v1",
        "gemini" => "https://generativelanguage.googleapis.com",
        "anthropic" => "https://api.anthropic.com",
        "openrouter" => "https://openrouter.ai/api/v1",
        "opencode" => "https://opencode.ai/zen/go/v1",
        _ => "",
    }
}

impl SettingsState {
    pub fn new(core: &shortcut_core::App) -> Self {
        let settings = core.config.settings();
        let mut forms = HashMap::new();
        forms.insert(
            "ollama",
            ProviderForm {
                key_input: String::new(),
                model_input: settings.ollama.default_model.clone(),
                base_url: settings.ollama.base_url.clone(),
            },
        );
        for (name, default) in PROVIDER_DEFAULTS {
            let model = settings
                .provider(name)
                .and_then(|config| config.default_model.clone())
                .filter(|model| !model.trim().is_empty())
                .unwrap_or_else(|| default.to_string());
            forms.insert(
                name,
                ProviderForm {
                    key_input: String::new(),
                    model_input: model,
                    base_url: settings
                        .provider(name)
                        .and_then(|config| config.base_url.clone())
                        .unwrap_or_default(),
                },
            );
        }
        let denylist_text = settings.screen_denylist.join("\n");
        Self {
            open: false,
            needs_place: false,
            needs_focus: false,
            section: SettingsSection::General,
            settings,
            forms,
            providers_status: Vec::new(),
            providers_loading: false,
            prompts: core.prompts(),
            prompt_modal: None,
            history_items: Vec::new(),
            search_input: String::new(),
            history_query: String::new(),
            history_offset: 0,
            history_has_more: true,
            history_selected: HashSet::new(),
            history_error: None,
            history_detail: None,
            denylist_text,
            denylist_dirty: false,
            capturing_hotkey: None,
            update_status: format!("Versi saat ini: {}", env!("CARGO_PKG_VERSION")),
            update_progress: None,
            update_busy: false,
            update_available: None,
            pending_rerun: None,
            confirm: None,
        }
    }

    pub fn reload(&mut self, core: &shortcut_core::App) {
        self.settings = core.config.settings();
        if !self.denylist_dirty {
            self.denylist_text = self.settings.screen_denylist.join("\n");
        }
        for (name, default) in PROVIDER_DEFAULTS {
            let model = self
                .settings
                .provider(name)
                .and_then(|config| config.default_model.clone())
                .filter(|model| !model.trim().is_empty())
                .unwrap_or_else(|| default.to_string());
            if let Some(form) = self.forms.get_mut(name) {
                if form.model_input.trim().is_empty() {
                    form.model_input = model;
                }
            }
        }
        if let Some(form) = self.forms.get_mut("ollama") {
            if form.base_url.trim().is_empty() {
                form.base_url = self.settings.ollama.base_url.clone();
            }
        }
    }

    pub fn switch_section(&mut self, section: SettingsSection, core: &shortcut_core::App) {
        self.section = section;
        match section {
            SettingsSection::Prompts => self.prompts = core.prompts(),
            SettingsSection::History => {
                self.reload_history(core);
            }
            _ => {}
        }
    }

    pub fn providers_ready(&mut self, statuses: Vec<ProviderStatus>) {
        self.providers_loading = false;
        self.providers_status = statuses;
    }

    pub fn reload_history(&mut self, core: &shortcut_core::App) {
        self.history_offset = 0;
        self.history_selected.clear();
        self.history_items.clear();
        self.history_has_more = true;
        self.history_error = None;
        self.load_history_more(core);
    }

    fn load_history_more(&mut self, core: &shortcut_core::App) {
        let query = self.history_query.trim();
        let result = if query.is_empty() {
            core.history_list(50, self.history_offset)
        } else {
            core.history_search(query, 50, self.history_offset)
        };
        match result {
            Ok(items) => {
                self.history_has_more = items.len() == 50;
                if self.history_offset == 0 {
                    self.history_items = items;
                } else {
                    self.history_items.extend(items);
                }
                self.history_offset += 50;
                self.history_error = None;
            }
            Err(error) => {
                self.history_error = Some(error.to_string());
                self.history_has_more = false;
            }
        }
    }

    fn open_history_detail(&mut self, core: &shortcut_core::App, ctx: &egui::Context, id: i64) {
        match core.history_get(id) {
            Ok(Some(detail)) => {
                let texture = detail
                    .thumb
                    .as_deref()
                    .and_then(|thumb| theme::texture_from_base64(ctx, thumb, "history-thumb"));
                self.history_detail = Some(HistoryDetailState { detail, texture });
            }
            Ok(None) => self.history_error = Some("Riwayat tidak ditemukan".to_string()),
            Err(error) => self.history_error = Some(error.to_string()),
        }
    }
}

impl SettingsState {
    pub fn refresh_providers_with_core(
        &mut self,
        core: &std::sync::Arc<shortcut_core::App>,
        force: bool,
    ) {
        if self.providers_loading {
            return;
        }
        self.providers_loading = true;
        let core = core.clone();
        crate::events::runtime().spawn(async move {
            let statuses = core.provider_statuses(force).await;
            crate::events::send(crate::events::AppEvent::ProvidersReady(statuses));
        });
    }
}

fn slugify_id(value: &str) -> String {
    let mut out = String::new();
    for ch in value.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        }
    }
    out = out.trim_matches('_').to_string();
    if out.len() > 32 {
        out.truncate(32);
    }
    if out.is_empty() {
        format!(
            "custom_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        )
    } else {
        out
    }
}

fn prompt_needs_content_slot(modal: &PromptModal) -> bool {
    modal.ct_text || modal.ct_code || modal.ct_screen
}

impl DesktopApp {
    pub(crate) fn draw_settings(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll_hotkey_capture(&ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui_widgets::title_bar(ui, "Shortcut AI — Pengaturan", |ui| {
                    ui_widgets::close_button(ui);
                    if ui
                        .add(
                            egui::Button::new(RichText::new("—").color(theme::text_secondary()))
                                .fill(Color32::TRANSPARENT),
                        )
                        .on_hover_text("Minimalkan")
                        .clicked()
                    {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                });

                let available = ui.available_size();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(230.0, available.y),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.add_space(12.0);
                            for (section, label) in [
                                (SettingsSection::General, "Umum"),
                                (SettingsSection::Screen, "Layar"),
                                (SettingsSection::Providers, "Provider AI"),
                                (SettingsSection::Prompts, "Prompt Kustom"),
                                (SettingsSection::History, "Riwayat"),
                                (SettingsSection::About, "Tentang"),
                            ] {
                                let active = self.settings.section == section;
                                let text = RichText::new(label).size(13.5).color(if active {
                                    theme::accent_hover()
                                } else {
                                    theme::text_secondary()
                                });
                                let button = egui::Button::new(text)
                                    .fill(if active {
                                        theme::accent_subtle()
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(egui::Stroke::NONE);
                                if ui.add_sized([206.0, 40.0], button).clicked() {
                                    self.settings.section = section;
                                    match section {
                                        SettingsSection::Providers => {
                                            if self.settings.providers_status.is_empty()
                                                && !self.settings.providers_loading
                                            {
                                                self.settings
                                                    .refresh_providers_with_core(&self.core, false);
                                            }
                                        }
                                        SettingsSection::Prompts => {
                                            self.settings.prompts = self.core.prompts();
                                        }
                                        SettingsSection::History => {
                                            self.settings.reload_history(&self.core);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), available.y),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    egui::Frame::new()
                                        .inner_margin(egui::Margin::symmetric(28, 22))
                                        .show(ui, |ui| {
                                            self.draw_settings_content(ui, &ctx);
                                        });
                                });
                        },
                    );
                });

                if let Some(toast) = &self.toast {
                    ui.label(
                        RichText::new(&toast.message)
                            .size(12.5)
                            .color(if toast.error {
                                theme::danger()
                            } else {
                                theme::accent_hover()
                            }),
                    );
                }
            });

        self.draw_prompt_modal(&ctx);
        self.draw_history_modal(&ctx);
        self.draw_confirm_dialog(&ctx);
    }

    fn draw_settings_content(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        match self.settings.section {
            SettingsSection::General => self.draw_general(ui),
            SettingsSection::Screen => self.draw_screen_section(ui),
            SettingsSection::Providers => self.draw_providers(ui),
            SettingsSection::Prompts => self.draw_prompts(ui),
            SettingsSection::History => self.draw_history(ui, ctx),
            SettingsSection::About => self.draw_about(ui),
        }
    }

    fn draw_general(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Umum").strong().size(21.0));
        ui.label(
            RichText::new("Perilaku dasar aplikasi dan pintasan global.")
                .size(13.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(12.0);

        ui.label(
            RichText::new("Pintasan global")
                .size(13.0)
                .color(theme::text_secondary()),
        );
        let capturing = self.settings.capturing_hotkey == Some(HotkeyTarget::General);
        let text = if capturing {
            "Tekan kombinasi tombol…".to_string()
        } else {
            ui_widgets::key_capture_text(&self.settings.settings.hotkey)
        };
        if ui
            .add_sized(
                [280.0, 36.0],
                egui::Button::new(RichText::new(text).monospace()),
            )
            .clicked()
        {
            self.settings.capturing_hotkey = if capturing {
                None
            } else {
                Some(HotkeyTarget::General)
            };
        }
        ui.label(
            RichText::new("Klik lalu tekan kombinasi. Minimal satu tombol pengubah (Ctrl/Alt/Shift) + satu tombol.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(10.0);

        ui.label(
            RichText::new("Bahasa tujuan bawaan")
                .size(13.0)
                .color(theme::text_secondary()),
        );
        let mut language = self.settings.settings.language.clone();
        egui::ComboBox::from_id_salt("settings-language")
            .selected_text(
                shortcut_core::prompts::LANGUAGES
                    .iter()
                    .find(|(code, _)| *code == language)
                    .map(|(_, name)| *name)
                    .unwrap_or(&language),
            )
            .show_ui(ui, |ui| {
                for (code, name) in shortcut_core::prompts::LANGUAGES {
                    ui.selectable_value(&mut language, code.to_string(), name);
                }
            });
        if language != self.settings.settings.language {
            match self.apply_settings_patch(serde_json::json!({ "language": language })) {
                Ok(()) => self.toast("Bahasa tujuan diperbarui", false),
                Err(error) => self.toast(error, true),
            }
        }
        ui.label(
            RichText::new("Dipakai oleh aksi Terjemahkan saat bahasa tidak dipilih manual.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(10.0);

        ui.label(
            RichText::new("Tema tampilan")
                .size(13.0)
                .color(theme::text_secondary()),
        );
        let mut theme_mode = self.settings.settings.theme.clone();
        egui::ComboBox::from_id_salt("settings-theme")
            .selected_text(theme_label(&theme_mode))
            .show_ui(ui, |ui| {
                for (value, label) in [
                    ("dark", "Gelap Lembut"),
                    ("light", "Terang"),
                    ("system", "Ikuti Sistem"),
                ] {
                    ui.selectable_value(&mut theme_mode, value.to_string(), label);
                }
            });
        if theme_mode != self.settings.settings.theme {
            match self.apply_settings_patch(serde_json::json!({ "theme": theme_mode })) {
                Ok(()) => self.toast(format!("Tema: {}", theme_label(&theme_mode)), false),
                Err(error) => self.toast(error, true),
            }
        }
        ui.label(
            RichText::new(
                "Gelap Lembut memakai latar slate dan teks terang yang lebih nyaman dibaca.",
            )
            .size(12.0)
            .color(theme::text_tertiary()),
        );
        ui.add_space(10.0);

        let mut autostart = self.settings.settings.autostart;
        if ui
            .checkbox(&mut autostart, "Jalankan otomatis saat login Windows")
            .changed()
        {
            match self.apply_settings_patch(serde_json::json!({ "autostart": autostart })) {
                Ok(()) => self.toast(
                    if autostart {
                        "Autostart diaktifkan"
                    } else {
                        "Autostart dinonaktifkan"
                    },
                    false,
                ),
                Err(error) => self.toast(error, true),
            }
        }
        ui.label(
            RichText::new("Aplikasi mulai tersembunyi di tray dan siap menerima pintasan global.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(10.0);

        let mut stream = self.settings.settings.stream_responses;
        if ui
            .checkbox(&mut stream, "Tampilkan jawaban bertahap")
            .changed()
        {
            match self.apply_settings_patch(serde_json::json!({ "stream_responses": stream })) {
                Ok(()) => self.toast(
                    if stream {
                        "Tampilan bertahap diaktifkan"
                    } else {
                        "Tampilan bertahap dinonaktifkan"
                    },
                    false,
                ),
                Err(error) => self.toast(error, true),
            }
        }
        ui.label(
            RichText::new(
                "Munculkan jawaban saat sedang dibuat. Nonaktifkan untuk menunggu hasil lengkap.",
            )
            .size(12.0)
            .color(theme::text_tertiary()),
        );
        ui.add_space(10.0);

        let mut auto_paste = self.settings.settings.auto_paste;
        if ui
            .checkbox(&mut auto_paste, "Tempel otomatis ke aplikasi asal")
            .changed()
        {
            match self.apply_settings_patch(serde_json::json!({ "auto_paste": auto_paste })) {
                Ok(()) => self.toast(
                    if auto_paste {
                        "Tempel otomatis diaktifkan"
                    } else {
                        "Tempel otomatis dinonaktifkan"
                    },
                    false,
                ),
                Err(error) => self.toast(error, true),
            }
        }
        ui.label(
            RichText::new("Hasil disalin ke clipboard lalu ditempel otomatis ke jendela yang aktif sebelum popup dibuka.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
    }

    fn draw_screen_section(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Layar").strong().size(21.0));
        ui.label(
            RichText::new("Kapsul Layar membaca jendela aktif hanya saat kamu menekan pintasan. Tidak ada tangkapan di background, dan tidak ada data yang dikirim sampai kamu memilih aksi.")
                .size(13.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(12.0);

        let mut enabled = self.settings.settings.screen_enabled;
        if ui.checkbox(&mut enabled, "Aktifkan Kapsul Layar").changed() {
            match self.apply_settings_patch(serde_json::json!({ "screen_enabled": enabled })) {
                Ok(()) => self.toast(
                    if enabled {
                        "Kapsul Layar diaktifkan"
                    } else {
                        "Kapsul Layar dinonaktifkan"
                    },
                    false,
                ),
                Err(error) => self.toast(error, true),
            }
        }
        ui.add_space(8.0);

        ui.label(
            RichText::new("Pintasan layar")
                .size(13.0)
                .color(theme::text_secondary()),
        );
        let capturing = self.settings.capturing_hotkey == Some(HotkeyTarget::Screen);
        let text = if capturing {
            "Tekan kombinasi tombol…".to_string()
        } else {
            ui_widgets::key_capture_text(&self.settings.settings.screen_hotkey)
        };
        if ui
            .add_sized(
                [280.0, 36.0],
                egui::Button::new(RichText::new(text).monospace()),
            )
            .clicked()
        {
            self.settings.capturing_hotkey = if capturing {
                None
            } else {
                Some(HotkeyTarget::Screen)
            };
        }
        ui.label(
            RichText::new("Pintasan ini bersifat global dan eksklusif — kombinasinya tidak bisa dipakai aplikasi lain. Ctrl+Shift+S adalah Save As di banyak aplikasi; ganti bila mengganggu.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(10.0);

        let mut store_thumb = self.settings.settings.store_screen_thumb;
        if ui
            .checkbox(
                &mut store_thumb,
                "Simpan pratinjau layar 24 jam (terenkripsi)",
            )
            .changed()
        {
            match self
                .apply_settings_patch(serde_json::json!({ "store_screen_thumb": store_thumb }))
            {
                Ok(()) => self.toast(
                    if store_thumb {
                        "Pratinjau layar disimpan 24 jam"
                    } else {
                        "Pratinjau layar tidak disimpan"
                    },
                    false,
                ),
                Err(error) => self.toast(error, true),
            }
        }
        ui.add_space(10.0);

        let mut redact = self.settings.settings.redact_sensitive;
        if ui.checkbox(&mut redact, "Samarkan data sensitif").changed() {
            match self.apply_settings_patch(serde_json::json!({ "redact_sensitive": redact })) {
                Ok(()) => self.toast(
                    if redact {
                        "Penyamaran data sensitif aktif"
                    } else {
                        "Penyamaran data sensitif nonaktif"
                    },
                    false,
                ),
                Err(error) => self.toast(error, true),
            }
        }
        ui.label(
            RichText::new("Kunci API, token, email, dan nomor kartu disamarkan pada teks. Gambar layar yang disertakan dikirim apa adanya — jangan aktifkan gambar bila layar berisi data rahasia.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(10.0);

        ui.label(
            RichText::new("Aplikasi yang tidak dibaca")
                .size(13.0)
                .color(theme::text_secondary()),
        );
        let response = ui.add(
            egui::TextEdit::multiline(&mut self.settings.denylist_text)
                .desired_width(f32::INFINITY)
                .desired_rows(5)
                .hint_text("keepass.exe\n1password.exe"),
        );
        if response.changed() {
            self.settings.denylist_dirty = true;
        }
        ui.label(
            RichText::new("Satu nama proses per baris, mis. keepass.exe. Password manager dan layar login sudah dikecualikan secara bawaan.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
        if self.settings.denylist_dirty && ui.add(theme::accent_button("Simpan daftar")).clicked() {
            let list: Vec<String> = self
                .settings
                .denylist_text
                .lines()
                .map(|line| line.trim().to_string())
                .filter(|line| !line.is_empty())
                .collect();
            match self.apply_settings_patch(serde_json::json!({ "screen_denylist": list })) {
                Ok(()) => {
                    self.settings.denylist_dirty = false;
                    self.toast("Daftar aplikasi disimpan", false);
                }
                Err(error) => self.toast(error, true),
            }
        }
    }

    fn provider_status(&self, name: &str) -> Option<&ProviderStatus> {
        self.settings
            .providers_status
            .iter()
            .find(|status| status.name == name)
    }

    fn draw_providers(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Provider AI").strong().size(21.0));
        ui.label(
            RichText::new("Kunci API disimpan di Windows Credential Manager, bukan di file konfigurasi. Klik Simpan & Pakai untuk mengaktifkan provider.")
                .size(13.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let loading = self.settings.providers_loading;
            if ui
                .add_enabled(!loading, egui::Button::new(if loading { "Menguji…" } else { "Tes koneksi" }))
                .clicked()
            {
                self.settings.refresh_providers_with_core(&self.core, true);
            }
            if loading {
                ui.spinner();
                ui.label(
                    RichText::new("Memeriksa provider & memuat daftar model… (bisa ±6 detik untuk OpenCode Go)")
                        .size(12.0)
                        .color(theme::text_tertiary()),
                );
            }
        });
        ui.add_space(8.0);

        let provider_names = PROVIDER_ORDER;
        for name in provider_names {
            self.draw_provider_card(ui, name);
        }
    }

    fn draw_provider_card(&mut self, ui: &mut Ui, name: &'static str) {
        let (label, desc) = provider_label(name);
        let status = self.provider_status(name).cloned();
        let configured = !name.eq("ollama")
            && self
                .settings
                .settings
                .provider(name)
                .map(|config| {
                    config
                        .api_key
                        .as_deref()
                        .map(|key| !key.trim().is_empty())
                        .unwrap_or(false)
                })
                .unwrap_or(false);
        let active = self.settings.settings.active_provider == name;

        theme::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                egui::Frame::new()
                    .fill(theme::raised())
                    .stroke(egui::Stroke::new(1.0, theme::border()))
                    .corner_radius(8)
                    .inner_margin(6)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(provider_initials(name))
                                .monospace()
                                .size(12.5)
                                .color(theme::text_secondary()),
                        );
                    });
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).strong().size(13.5));
                    ui.label(RichText::new(desc).size(12.0).color(theme::text_tertiary()));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (badge_text, color) = if self.settings.providers_loading && status.is_none()
                    {
                        ("Memeriksa…".to_string(), theme::text_tertiary())
                    } else if let Some(status) = &status {
                        if !status.configured && name != "ollama" {
                            ("Belum ada kunci".to_string(), theme::text_tertiary())
                        } else if !status.enabled {
                            ("Belum aktif".to_string(), theme::text_tertiary())
                        } else if status.healthy {
                            (
                                format!("Siap ({} model)", status.models.len()),
                                theme::success(),
                            )
                        } else {
                            ("Offline".to_string(), theme::danger())
                        }
                    } else if !configured && name != "ollama" {
                        ("Belum ada kunci".to_string(), theme::text_tertiary())
                    } else if active {
                        ("Aktif".to_string(), theme::success())
                    } else {
                        ("Belum aktif".to_string(), theme::text_tertiary())
                    };
                    ui_widgets::pill(ui, &badge_text, color);
                });
            });
            ui.add_space(4.0);

            if name == "ollama" {
                ui.label(
                    RichText::new("Base URL")
                        .size(12.0)
                        .color(theme::text_secondary()),
                );
                if let Some(form) = self.settings.forms.get_mut(name) {
                    ui.add(
                        egui::TextEdit::singleline(&mut form.base_url)
                            .desired_width(f32::INFINITY)
                            .hint_text("http://localhost:11434"),
                    );
                }
            } else {
                ui.label(
                    RichText::new("API key")
                        .size(12.0)
                        .color(theme::text_secondary()),
                );
                let stored_mask = self
                    .settings
                    .settings
                    .provider(name)
                    .and_then(|config| config.api_key.as_deref())
                    .filter(|key| !key.trim().is_empty())
                    .map(mask_key);
                let hint = stored_mask
                    .map(|mask| format!("Tersimpan: {mask} (kosongkan = tetap)"))
                    .unwrap_or_else(|| "Masukkan kunci API".to_string());
                if let Some(form) = self.settings.forms.get_mut(name) {
                    ui.add(
                        egui::TextEdit::singleline(&mut form.key_input)
                            .password(true)
                            .desired_width(f32::INFINITY)
                            .hint_text(hint),
                    );
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Base URL (opsional)")
                        .size(12.0)
                        .color(theme::text_secondary()),
                );
                if let Some(form) = self.settings.forms.get_mut(name) {
                    ui.add(
                        egui::TextEdit::singleline(&mut form.base_url)
                            .desired_width(f32::INFINITY)
                            .hint_text(provider_default_base(name)),
                    );
                }
                ui.label(
                    RichText::new("Kosongkan untuk endpoint bawaan. Cocok untuk proxy atau server OpenAI-compatible.")
                        .size(12.0)
                        .color(theme::text_tertiary()),
                );
            }

            // Model field + dropdown (when the provider returned a model list)
            ui.add_space(4.0);
            ui.label(
                RichText::new("Model bawaan")
                    .size(12.0)
                    .color(theme::text_secondary()),
            );
            if let Some(form) = self.settings.forms.get_mut(name) {
                let hint = match name {
                    "ollama" => "llama3.2",
                    other => provider_default(other),
                };
                ui.add(
                    egui::TextEdit::singleline(&mut form.model_input)
                        .desired_width(f32::INFINITY)
                        .hint_text(hint),
                );
            }
            let models: Vec<String> = status
                .as_ref()
                .map(|status| status.models.clone())
                .unwrap_or_default();
            if !models.is_empty() {
                let selected = self
                    .settings
                    .forms
                    .get(name)
                    .map(|form| form.model_input.clone())
                    .unwrap_or_default();
                let mut choose: Option<String> = None;
                egui::ComboBox::from_id_salt(("model-picker", name))
                    .selected_text(if models.contains(&selected) {
                        selected.clone()
                    } else {
                        format!("Pilih model dari daftar ({} model)…", models.len())
                    })
                    .width(ui.available_width().min(560.0))
                    .show_ui(ui, |ui| {
                        for model in &models {
                            if ui.selectable_label(selected == *model, model).clicked() {
                                choose = Some(model.clone());
                            }
                        }
                    });
                if let Some(model) = choose {
                    if let Some(form) = self.settings.forms.get_mut(name) {
                        form.model_input = model;
                    }
                }
            } else if self.settings.providers_loading {
                ui.label(
                    RichText::new("Memuat daftar model…")
                        .size(12.0)
                        .color(theme::text_tertiary()),
                );
            }
            ui.add_space(4.0);

            let form = self
                .settings
                .forms
                .get(name)
                .map(|form| {
                    (
                        form.key_input.clone(),
                        form.model_input.clone(),
                        form.base_url.clone(),
                    )
                })
                .unwrap_or_default();
            ui.horizontal(|ui| {
                if ui.add(theme::accent_button("Simpan & Pakai")).clicked() {
                    if let Err(error) = self.save_provider(name, &form.0, &form.1, &form.2) {
                        self.toast(error, true);
                    }
                }
                if name != "ollama"
                    && ui
                        .add_enabled(configured, egui::Button::new("Hapus kunci"))
                        .clicked()
                {
                    self.settings.confirm = Some(ConfirmDialog {
                        message: format!(
                            "Hapus kunci API {label} yang tersimpan di Windows Credential Manager?"
                        ),
                        confirm_label: "Hapus kunci".to_string(),
                        action: ConfirmAction::ClearProviderKey(name),
                    });
                }
            });
            if name == "opencode" && status.is_some() && !self.settings.providers_loading {
                let model_count = status.as_ref().map(|s| s.models.len()).unwrap_or(0);
                if model_count > 0 {
                    ui.label(
                        RichText::new(format!(
                            "Daftar model dimuat dari OpenCode Go ({model_count} model)."
                        ))
                        .size(12.0)
                        .color(theme::text_tertiary()),
                    );
                }
            }
        });
        ui.add_space(6.0);
    }

    fn save_provider(
        &mut self,
        name: &'static str,
        key_input: &str,
        model_input: &str,
        base_url: &str,
    ) -> Result<(), String> {
        let model = if model_input.trim().is_empty() {
            if name == "ollama" {
                "llama3.2".to_string()
            } else {
                provider_default(name).to_string()
            }
        } else {
            model_input.trim().to_string()
        };
        let mut patch = serde_json::Map::new();
        if name == "ollama" {
            let url = if base_url.trim().is_empty() {
                "http://localhost:11434".to_string()
            } else {
                base_url.trim().to_string()
            };
            patch.insert(
                "ollama".to_string(),
                serde_json::json!({ "base_url": url, "default_model": model, "enabled": true }),
            );
        } else {
            let key = key_input.trim();
            let masked = key.contains('•')
                || key.contains("****")
                || key == shortcut_core::config::API_KEY_PLACEHOLDER;
            let has_stored = self
                .settings
                .settings
                .provider(name)
                .and_then(|config| config.api_key.as_deref())
                .map(|value| !value.trim().is_empty())
                .unwrap_or(false);
            if key.is_empty() && !has_stored {
                return Err("Masukkan kunci API yang valid".to_string());
            }
            let mut config = serde_json::Map::new();
            if !key.is_empty() && !masked {
                config.insert("api_key".to_string(), serde_json::json!(key));
            }
            config.insert("base_url".to_string(), serde_json::json!(base_url.trim()));
            config.insert("default_model".to_string(), serde_json::json!(model));
            config.insert("enabled".to_string(), serde_json::json!(true));
            patch.insert(name.to_string(), serde_json::Value::Object(config));
        }
        patch.insert("active_provider".to_string(), serde_json::json!(name));
        patch.insert("onboarded".to_string(), serde_json::json!(true));
        self.apply_settings_patch(serde_json::Value::Object(patch))?;
        if let Some(form) = self.settings.forms.get_mut(name) {
            form.key_input.clear();
        }
        let (label, _) = provider_label(name);
        self.toast(format!("{label} tersimpan dan aktif"), false);
        self.settings.refresh_providers_with_core(&self.core, true);
        Ok(())
    }

    fn draw_prompts(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.add(theme::accent_button("+ Tambah Prompt")).clicked() {
                    self.settings.prompt_modal = Some(PromptModal {
                        editing_id: None,
                        id: String::new(),
                        name: String::new(),
                        icon: "✨".to_string(),
                        description: String::new(),
                        template: String::new(),
                        ct_text: true,
                        ct_code: false,
                        ct_image: false,
                        ct_screen: false,
                        needs_vision: false,
                        error: None,
                    });
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new("Prompt Kustom").strong().size(21.0));
                    ui.add(
                        egui::Label::new(
                            RichText::new("Setiap prompt menjadi satu aksi di popup. Gunakan {content} untuk teks yang disorot, {target_lang} untuk bahasa tujuan, dan {user_prompt} untuk input bebas.")
                                .size(13.0)
                                .color(theme::text_tertiary()),
                        )
                        .wrap(),
                    );
                });
            });
        });
        ui.add_space(8.0);

        let prompts = self.settings.prompts.clone();
        if prompts.is_empty() {
            ui.label(RichText::new("Belum ada custom prompt.").color(theme::text_tertiary()));
            return;
        }
        let mut edit_id: Option<String> = None;
        let mut delete: Option<(String, String)> = None;
        for prompt in &prompts {
            theme::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&prompt.icon).size(16.0));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&prompt.name).strong().size(13.5));
                        ui.add(
                            egui::Label::new(
                                RichText::new(if prompt.description.trim().is_empty() {
                                    prompt.prompt_template.chars().take(80).collect::<String>()
                                } else {
                                    prompt.description.clone()
                                })
                                .size(12.0)
                                .color(theme::text_tertiary()),
                            )
                            .truncate(),
                        );
                        ui.horizontal(|ui| {
                            for kind in &prompt.content_types {
                                ui_widgets::pill(ui, kind, theme::text_tertiary());
                            }
                            if prompt.needs_vision {
                                ui_widgets::pill(ui, "vision", theme::accent());
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Hapus").clicked() {
                            delete = Some((prompt.id.clone(), prompt.name.clone()));
                        }
                        if ui.small_button("Edit").clicked() {
                            edit_id = Some(prompt.id.clone());
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
        if let Some(id) = edit_id {
            if let Some(prompt) = prompts.iter().find(|prompt| prompt.id == id) {
                self.settings.prompt_modal = Some(PromptModal {
                    editing_id: Some(prompt.id.clone()),
                    id: prompt.id.clone(),
                    name: prompt.name.clone(),
                    icon: prompt.icon.clone(),
                    description: prompt.description.clone(),
                    template: prompt.prompt_template.clone(),
                    ct_text: prompt.content_types.iter().any(|kind| kind == "text"),
                    ct_code: prompt.content_types.iter().any(|kind| kind == "code"),
                    ct_image: prompt.content_types.iter().any(|kind| kind == "image"),
                    ct_screen: prompt.content_types.iter().any(|kind| kind == "screen"),
                    needs_vision: prompt.needs_vision,
                    error: None,
                });
            }
        }
        if let Some((id, name)) = delete {
            self.settings.confirm = Some(ConfirmDialog {
                message: format!("Hapus prompt \"{name}\" ({id})?"),
                confirm_label: "Hapus".to_string(),
                action: ConfirmAction::DeletePrompt(id, name),
            });
        }
    }

    fn draw_history(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.label(RichText::new("Riwayat").strong().size(21.0));
        ui.label(
            RichText::new("Semua interaksi tersimpan lokal dan bisa dicari.")
                .size(13.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Simpan riwayat")
                    .size(13.0)
                    .color(theme::text_secondary()),
            );
            let mut days = self.settings.settings.history_retention_days;
            let selected = match days {
                7 => "7 hari",
                30 => "30 hari",
                90 => "90 hari",
                _ => "Selamanya",
            };
            egui::ComboBox::from_id_salt("history-retention")
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    for (value, label) in [
                        (0u32, "Selamanya"),
                        (7, "7 hari"),
                        (30, "30 hari"),
                        (90, "90 hari"),
                    ] {
                        ui.selectable_value(&mut days, value, label);
                    }
                });
            if days != self.settings.settings.history_retention_days {
                match self
                    .apply_settings_patch(serde_json::json!({ "history_retention_days": days }))
                {
                    Ok(()) => {
                        let _ = self.core.cleanup_history();
                        self.toast(
                            if days == 0 {
                                "Riwayat disimpan selamanya".to_string()
                            } else {
                                format!("Riwayat disimpan {days} hari")
                            },
                            false,
                        );
                        self.settings.reload_history(&self.core);
                    }
                    Err(error) => self.toast(error, true),
                }
            }
        });

        let mut clear_on_exit = self.settings.settings.clear_history_on_exit;
        if ui
            .checkbox(&mut clear_on_exit, "Hapus riwayat saat keluar")
            .changed()
        {
            match self
                .apply_settings_patch(serde_json::json!({ "clear_history_on_exit": clear_on_exit }))
            {
                Ok(()) => self.toast(
                    if clear_on_exit {
                        "Hapus riwayat saat keluar aktif"
                    } else {
                        "Hapus riwayat saat keluar nonaktif"
                    },
                    false,
                ),
                Err(error) => self.toast(error, true),
            }
        }
        ui.label(
            RichText::new("Berlaku saat keluar lewat menu tray.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
        if ui.button("Hapus pratinjau layar").clicked() {
            match self.core.history.clear_thumbs() {
                Ok(count) => {
                    self.toast(format!("{count} pratinjau layar dihapus"), false);
                    self.settings.reload_history(&self.core);
                }
                Err(error) => self.toast(error.to_string(), true),
            }
        }
        ui.separator();

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.settings.search_input)
                    .hint_text("Cari riwayat…")
                    .desired_width(220.0),
            );
            if ui.button("Cari").clicked() {
                self.settings.history_query = self.settings.search_input.trim().to_string();
                self.settings.reload_history(&self.core);
            }
            if ui.button("Reset").clicked() {
                self.settings.search_input.clear();
                self.settings.history_query.clear();
                self.settings.reload_history(&self.core);
            }
            let all_checked = !self.settings.history_items.is_empty()
                && self
                    .settings
                    .history_items
                    .iter()
                    .all(|item| self.settings.history_selected.contains(&item.id));
            let mut select_all = all_checked;
            if ui.checkbox(&mut select_all, "Pilih tampil").changed() {
                if select_all {
                    for item in &self.settings.history_items {
                        self.settings.history_selected.insert(item.id);
                    }
                } else {
                    self.settings.history_selected.clear();
                }
            }
            ui_widgets::pill(
                ui,
                &format!(
                    "{} item{}",
                    self.settings.history_items.len(),
                    if self.settings.history_selected.is_empty() {
                        String::new()
                    } else {
                        format!(" · {} terpilih", self.settings.history_selected.len())
                    }
                ),
                theme::text_tertiary(),
            );
        });
        ui.horizontal(|ui| {
            let selected: Vec<i64> = self.settings.history_selected.iter().copied().collect();
            if ui
                .add_enabled(!selected.is_empty(), egui::Button::new("Ekspor terpilih"))
                .clicked()
            {
                match self.core.export_markdown(&selected) {
                    Ok(markdown) => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Markdown", &["md"])
                            .set_file_name("shortcut-ai-export.md")
                            .save_file()
                        {
                            match std::fs::write(&path, markdown) {
                                Ok(()) => {
                                    self.toast(format!("Tersimpan: {}", path.display()), false)
                                }
                                Err(error) => self.toast(format!("Ekspor gagal: {error}"), true),
                            }
                        }
                    }
                    Err(error) => self.toast(error.to_string(), true),
                }
            }
            if ui
                .add_enabled(!selected.is_empty(), egui::Button::new("Hapus terpilih"))
                .clicked()
            {
                self.settings.confirm = Some(ConfirmDialog {
                    message: format!("Hapus {} item terpilih?", selected.len()),
                    confirm_label: "Hapus".to_string(),
                    action: ConfirmAction::DeleteHistory(selected),
                });
            }
            if ui
                .add_enabled(
                    !self.settings.history_items.is_empty(),
                    egui::Button::new("Hapus semua"),
                )
                .clicked()
            {
                self.settings.confirm = Some(ConfirmDialog {
                    message:
                        "Hapus SEMUA riwayat interaksi AI? Tindakan ini tidak dapat dibatalkan."
                            .to_string(),
                    confirm_label: "Hapus semua".to_string(),
                    action: ConfirmAction::ClearHistory,
                });
            }
        });
        if let Some(error) = &self.settings.history_error {
            ui.label(RichText::new(error).size(12.5).color(theme::danger()));
        }

        ui.separator();
        let items = self.settings.history_items.clone();
        if items.is_empty() {
            ui.label(
                RichText::new(if self.settings.history_query.is_empty() {
                    "Belum ada interaksi. Gunakan pintasan untuk memulai aksi AI."
                } else {
                    "Tidak ada hasil."
                })
                .size(13.0)
                .color(theme::text_tertiary()),
            );
        }
        let mut view_id: Option<i64> = None;
        let mut delete_id: Option<i64> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for item in &items {
                    let (icon, name) = action_meta(&item.action_id);
                    let checked = self.settings.history_selected.contains(&item.id);
                    theme::card_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mut selected = checked;
                            if ui.checkbox(&mut selected, "").changed() {
                                if selected {
                                    self.settings.history_selected.insert(item.id);
                                } else {
                                    self.settings.history_selected.remove(&item.id);
                                }
                            }
                            ui.label(RichText::new(icon).size(15.0));
                            ui.vertical(|ui| {
                                ui.label(RichText::new(name).strong().size(13.0));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            item.content_preview
                                                .chars()
                                                .take(90)
                                                .collect::<String>(),
                                        )
                                        .size(12.0)
                                        .color(theme::text_tertiary()),
                                    )
                                    .truncate(),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {}",
                                        item.created_at
                                            .replace('T', " ")
                                            .chars()
                                            .take(19)
                                            .collect::<String>(),
                                        item.provider
                                    ))
                                    .size(11.5)
                                    .color(theme::text_tertiary()),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Hapus").clicked() {
                                    delete_id = Some(item.id);
                                }
                                if ui.small_button("Lihat").clicked() {
                                    view_id = Some(item.id);
                                }
                            });
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        if let Some(id) = view_id {
            self.settings.open_history_detail(&self.core, ctx, id);
        }
        if let Some(id) = delete_id {
            self.settings.confirm = Some(ConfirmDialog {
                message: "Hapus item riwayat ini?".to_string(),
                confirm_label: "Hapus".to_string(),
                action: ConfirmAction::DeleteHistory(vec![id]),
            });
        }
        if self.settings.history_has_more {
            ui.add_space(6.0);
            if ui.button("Muat lebih banyak").clicked() {
                self.settings.load_history_more(&self.core);
            }
        }
    }

    fn draw_about(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Tentang").strong().size(21.0));
        ui.label(
            RichText::new("AI assistant ringan untuk Windows, ditulis dalam Rust.")
                .size(13.0)
                .color(theme::text_tertiary()),
        );
        ui.add_space(10.0);
        theme::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                egui::Frame::new()
                    .fill(theme::raised())
                    .corner_radius(12)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.label(RichText::new("⚡").size(26.0));
                    });
                ui.vertical(|ui| {
                    ui.label(RichText::new("Shortcut AI").strong().size(15.0));
                    ui.label(
                        RichText::new(format!(
                            "Versi {} · Rust + egui (native UI) · GPL-3.0-or-later",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .size(12.5)
                        .color(theme::text_tertiary()),
                    );
                    ui.label(
                        RichText::new("Tanpa WebView/JavaScript. Riwayat dan pengaturan tersimpan lokal; konten hanya dikirim ke provider saat kamu memilih aksi.")
                            .size(12.5)
                            .color(theme::text_secondary()),
                    );
                });
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Buka folder data").clicked() {
                crate::platform::open_folder(&self.core.paths.data_dir);
            }
            if ui.button("Kode sumber").clicked() {
                crate::platform::open_external("https://github.com/gnwancode/shortcut-ai");
            }
            if ui.button("Lisensi GPL-3.0").clicked() {
                crate::platform::open_external(
                    "https://github.com/gnwancode/shortcut-ai/blob/main/LICENSE",
                );
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let label = if self.settings.update_busy {
                "Memeriksa…"
            } else {
                "Periksa pembaruan"
            };
            if ui
                .add_enabled(!self.settings.update_busy, egui::Button::new(label))
                .clicked()
            {
                self.settings.update_busy = true;
                self.settings.update_progress = None;
                self.settings.update_available = None;
                self.settings.update_status = "Memeriksa pembaruan…".to_string();
                crate::update::spawn_check();
            }
            ui.label(
                RichText::new(&self.settings.update_status)
                    .size(12.5)
                    .color(theme::text_tertiary()),
            );
        });
        if let Some(info) = self.settings.update_available.clone() {
            ui.add_space(6.0);
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(format!("Pembaruan v{} tersedia", info.version))
                        .strong()
                        .size(15.0),
                );
                if info.notes.is_empty() {
                    ui.label(
                        RichText::new("Tidak ada catatan rilis.")
                            .size(12.5)
                            .color(theme::text_tertiary()),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("update-notes")
                        .max_height(120.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&info.notes)
                                        .size(12.5)
                                        .color(theme::text_secondary()),
                                )
                                .wrap(),
                            );
                        });
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.settings.update_busy,
                            theme::accent_button("Unduh & Pasang"),
                        )
                        .clicked()
                    {
                        self.settings.update_busy = true;
                        self.settings.update_progress = Some(0.0);
                        self.settings.update_status = format!("Mengunduh v{}…", info.version);
                        crate::update::spawn_install(info.clone());
                    }
                    if ui
                        .add_enabled(!self.settings.update_busy, egui::Button::new("Nanti"))
                        .clicked()
                    {
                        self.settings.update_available = None;
                        self.settings.update_status = "Pembaruan ditunda.".to_string();
                    }
                });
            });
        }
        if let Some(progress) = self.settings.update_progress {
            ui.add_space(4.0);
            ui.add(egui::ProgressBar::new(progress).desired_width(320.0));
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new("Pembaruan diunduh dari GitHub Releases dan diverifikasi dengan kunci publik minisign aplikasi. Aplikasi akan ditutup saat pemasangan dimulai.")
                .size(12.0)
                .color(theme::text_tertiary()),
        );
    }

    fn poll_hotkey_capture(&mut self, ctx: &egui::Context) {
        let Some(target) = self.settings.capturing_hotkey else {
            return;
        };
        let events = ctx.input(|input| input.events.clone());
        for event in events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            {
                if key == Key::Escape {
                    self.settings.capturing_hotkey = None;
                    return;
                }
                let Some(key_name) = egui_key_name(key) else {
                    continue;
                };
                let mut parts = Vec::new();
                if modifiers.ctrl || modifiers.command {
                    parts.push("CommandOrControl".to_string());
                }
                if modifiers.alt {
                    parts.push("Alt".to_string());
                }
                if modifiers.shift {
                    parts.push("Shift".to_string());
                }
                if parts.is_empty() {
                    continue;
                }
                parts.push(key_name.to_string());
                let hotkey = parts.join("+");
                let patch = match target {
                    HotkeyTarget::General => serde_json::json!({ "hotkey": hotkey }),
                    HotkeyTarget::Screen => serde_json::json!({ "screen_hotkey": hotkey }),
                };
                match self.apply_settings_patch(patch) {
                    Ok(()) => {
                        self.settings.capturing_hotkey = None;
                        self.toast(format!("Hotkey diperbarui: {hotkey}"), false);
                    }
                    Err(error) => {
                        self.toast(error, true);
                        self.settings.capturing_hotkey = None;
                    }
                }
                return;
            }
        }
    }

    fn draw_prompt_modal(&mut self, ctx: &egui::Context) {
        let Some(modal) = self.settings.prompt_modal.as_mut() else {
            return;
        };
        let mut close = false;
        let mut save = false;
        let title = if modal.editing_id.is_some() {
            "Edit Prompt"
        } else {
            "Tambah Prompt"
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(RichText::new("ID (huruf kecil, angka, - _)").size(12.0));
                ui.add_enabled(
                    modal.editing_id.is_none(),
                    egui::TextEdit::singleline(&mut modal.id)
                        .hint_text("mis. ringkas_rapi")
                        .desired_width(f32::INFINITY),
                );
                ui.label(RichText::new("Nama aksi").size(12.0));
                ui.add(egui::TextEdit::singleline(&mut modal.name).desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Ikon").size(12.0));
                        ui.add_sized([60.0, 28.0], egui::TextEdit::singleline(&mut modal.icon));
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Deskripsi singkat").size(12.0));
                        ui.add(
                            egui::TextEdit::singleline(&mut modal.description)
                                .hint_text("Tampil di bawah nama aksi")
                                .desired_width(340.0),
                        );
                    });
                });
                ui.label(RichText::new("Template prompt").size(12.0));
                ui.add(
                    egui::TextEdit::multiline(&mut modal.template)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .hint_text("Jelaskan teks berikut:\n{content}"),
                );
                let needs_slot = prompt_needs_content_slot(modal);
                if needs_slot && !modal.template.is_empty() && !modal.template.contains("{content}")
                {
                    ui.label(
                        RichText::new("Template teks/layar harus mengandung {content}.")
                            .size(12.0)
                            .color(theme::danger()),
                    );
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut modal.ct_text, "Teks");
                    ui.checkbox(&mut modal.ct_code, "Kode");
                    ui.checkbox(&mut modal.ct_image, "Gambar");
                    ui.checkbox(&mut modal.ct_screen, "Layar");
                });
                ui.checkbox(&mut modal.needs_vision, "Butuh gambar (vision)");
                if let Some(error) = &modal.error {
                    ui.label(RichText::new(error).size(12.5).color(theme::danger()));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Batal").clicked() {
                        close = true;
                    }
                    if ui.add(theme::accent_button("Simpan")).clicked() {
                        save = true;
                    }
                });
            });

        if close {
            self.settings.prompt_modal = None;
            return;
        }
        if save {
            let payload = {
                let modal = self.settings.prompt_modal.as_ref().unwrap();
                let mut content_types = Vec::new();
                if modal.ct_text {
                    content_types.push("text".to_string());
                }
                if modal.ct_code {
                    content_types.push("code".to_string());
                }
                if modal.ct_image {
                    content_types.push("image".to_string());
                }
                if modal.ct_screen {
                    content_types.push("screen".to_string());
                }
                let id = if let Some(editing) = &modal.editing_id {
                    editing.clone()
                } else if modal.id.trim().is_empty() {
                    slugify_id(&modal.name)
                } else {
                    slugify_id(&modal.id)
                };
                (
                    modal.editing_id.clone(),
                    CustomPrompt {
                        id,
                        name: modal.name.trim().to_string(),
                        icon: if modal.icon.trim().is_empty() {
                            "💬".to_string()
                        } else {
                            modal.icon.trim().to_string()
                        },
                        prompt_template: modal.template.clone(),
                        description: modal.description.trim().to_string(),
                        content_types,
                        needs_vision: modal.needs_vision,
                    },
                )
            };
            let (editing_id, prompt) = payload;
            let mut error: Option<String> = None;
            if prompt.name.is_empty() {
                error = Some("Nama wajib diisi".to_string());
            } else if prompt.prompt_template.trim().is_empty() {
                error = Some("Template wajib diisi".to_string());
            } else if prompt.content_types.is_empty() {
                error = Some("Pilih minimal satu tipe konten".to_string());
            } else if prompt.content_types.iter().any(|kind| kind != "image")
                && !prompt.prompt_template.contains("{content}")
            {
                error = Some("Template harus mengandung {content}".to_string());
            } else if !prompt
                .id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
                || prompt.id.is_empty()
                || prompt.id.len() > 64
            {
                error = Some("ID harus 1-64 karakter: huruf kecil, angka, - _".to_string());
            }
            if let Some(error) = error {
                if let Some(modal) = self.settings.prompt_modal.as_mut() {
                    modal.error = Some(error);
                }
            } else {
                let mut prompts = self.settings.prompts.clone();
                if let Some(editing) = editing_id {
                    if let Some(index) = prompts.iter().position(|item| item.id == editing) {
                        prompts[index] = prompt;
                    }
                } else {
                    if prompts.iter().any(|item| item.id == prompt.id) {
                        if let Some(modal) = self.settings.prompt_modal.as_mut() {
                            modal.error =
                                Some(format!("Prompt dengan ID '{}' sudah ada", prompt.id));
                        }
                        return;
                    }
                    prompts.push(prompt);
                }
                match self.core.save_prompts(prompts) {
                    Ok(saved) => {
                        self.settings.prompts = saved;
                        self.settings.prompt_modal = None;
                        self.toast("Prompt disimpan", false);
                    }
                    Err(error) => {
                        if let Some(modal) = self.settings.prompt_modal.as_mut() {
                            modal.error = Some(error.to_string());
                        }
                    }
                }
            }
        }
    }

    fn draw_history_modal(&mut self, ctx: &egui::Context) {
        let Some(detail) = self.settings.history_detail.as_ref() else {
            return;
        };
        let detail = detail.detail.clone();
        let texture = self
            .settings
            .history_detail
            .as_ref()
            .and_then(|state| state.texture.clone());
        let (icon, name) = action_meta(&detail.action_id);
        let mut close = false;
        let mut copy = false;
        let mut export = false;
        let mut rerun = false;
        let can_rerun = detail.source != "screen" && !detail.content.trim().is_empty();
        egui::Window::new(format!("{icon} {name}"))
            .collapsible(false)
            .resizable(true)
            .default_size([680.0, 560.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("{} · {}", detail.provider, detail.model))
                        .size(12.0)
                        .color(theme::text_tertiary()),
                );
                ui.separator();
                ui.label(RichText::new("Input:").strong().size(12.5));
                egui::ScrollArea::vertical()
                    .id_salt("history-input")
                    .max_height(64.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&detail.content)
                                    .size(12.5)
                                    .color(theme::text_secondary()),
                            )
                            .selectable(true),
                        );
                    });
                if detail.source == "screen" {
                    ui.horizontal_wrapped(|ui| {
                        if !detail.app.is_empty() {
                            ui.label(
                                RichText::new(format!("Aplikasi: {}", detail.app))
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            );
                        }
                        if !detail.title.is_empty() {
                            ui.label(
                                RichText::new(format!("Jendela: {}", detail.title))
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            );
                        }
                        if !detail.url.is_empty() {
                            ui.label(
                                RichText::new(format!("URL: {}", detail.url))
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            );
                        }
                    });
                }
                if let Some(texture) = &texture {
                    ui_widgets::show_texture(ui, texture, egui::vec2(300.0, 126.0), 8.0);
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("history-response")
                    .max_height(150.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        crate::markdown::render(ui, &detail.response);
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(can_rerun, egui::Button::new("Jalankan ulang")).clicked() {
                        rerun = true;
                    }
                    if ui.button("Salin").clicked() {
                        copy = true;
                    }
                    if ui.button("Ekspor").clicked() {
                        export = true;
                    }
                    if ui.button("Tutup").clicked() {
                        close = true;
                    }
                });
                if detail.source == "screen" {
                    ui.label(
                        RichText::new("Aksi layar perlu capture ulang; riwayat tidak menyimpan konteks layar lengkap.")
                            .size(12.0)
                            .color(theme::text_tertiary()),
                    );
                }
            });
        if close {
            self.settings.history_detail = None;
        }
        if rerun {
            let (name, icon) = self
                .core
                .prompts()
                .into_iter()
                .find(|prompt| prompt.id == detail.action_id)
                .map(|prompt| (prompt.name, prompt.icon))
                .unwrap_or_else(|| {
                    let (icon, name) = action_meta(&detail.action_id);
                    (name.to_string(), icon.to_string())
                });
            self.settings.pending_rerun = Some((
                shortcut_core::actions::RunRequest {
                    action_id: detail.action_id.clone(),
                    content: detail.content.clone(),
                    image_base64: None,
                    image_mime_type: None,
                    target_lang: None,
                    user_prompt: None,
                    provider: None,
                    model: None,
                    screen: None,
                },
                name,
                icon,
            ));
            self.settings.history_detail = None;
        }
        if copy {
            let _ = crate::clipboard::copy_text(&detail.response);
            self.toast("Jawaban disalin", false);
        }
        if export {
            match self.core.export_markdown(&[detail.id]) {
                Ok(markdown) => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Markdown", &["md"])
                        .set_file_name(format!("shortcut-ai-{}.md", detail.id))
                        .save_file()
                    {
                        match std::fs::write(&path, markdown) {
                            Ok(()) => self.toast("Ekspor tersimpan", false),
                            Err(error) => self.toast(format!("Ekspor gagal: {error}"), true),
                        }
                    }
                }
                Err(error) => self.toast(error.to_string(), true),
            }
        }
    }

    fn draw_confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.settings.confirm.as_ref() else {
            return;
        };
        let message = dialog.message.clone();
        let confirm_label = dialog.confirm_label.clone();
        let mut confirmed = false;
        let mut cancelled = false;
        egui::Window::new("Konfirmasi")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.add(egui::Label::new(RichText::new(&message).size(13.0)).wrap());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Batal").clicked() {
                        cancelled = true;
                    }
                    if ui.add(theme::accent_button(confirm_label)).clicked() {
                        confirmed = true;
                    }
                });
            });
        if cancelled {
            self.settings.confirm = None;
            return;
        }
        if confirmed {
            let Some(dialog) = self.settings.confirm.take() else {
                return;
            };
            match dialog.action {
                ConfirmAction::ClearProviderKey(name) => {
                    let mut provider_patch = serde_json::Map::new();
                    provider_patch.insert("api_key".to_string(), serde_json::Value::Null);
                    let mut patch = serde_json::Map::new();
                    patch.insert(name.to_string(), serde_json::Value::Object(provider_patch));
                    match self.apply_settings_patch(serde_json::Value::Object(patch)) {
                        Ok(()) => {
                            if let Some(form) = self.settings.forms.get_mut(name) {
                                form.key_input.clear();
                            }
                            let (label, _) = provider_label(name);
                            self.toast(format!("Kunci {label} dihapus"), false);
                            self.settings.refresh_providers_with_core(&self.core, true);
                        }
                        Err(error) => self.toast(error, true),
                    }
                }
                ConfirmAction::DeletePrompt(id, name) => {
                    let prompts: Vec<CustomPrompt> = self
                        .settings
                        .prompts
                        .iter()
                        .filter(|prompt| prompt.id != id)
                        .cloned()
                        .collect();
                    match self.core.save_prompts(prompts) {
                        Ok(saved) => {
                            self.settings.prompts = saved;
                            self.toast(format!("Prompt \"{name}\" dihapus"), false);
                        }
                        Err(error) => self.toast(error.to_string(), true),
                    }
                }
                ConfirmAction::DeleteHistory(ids) => {
                    let mut deleted = 0;
                    for id in ids {
                        if let Ok(true) = self.core.history_delete(id) {
                            deleted += 1;
                        }
                        self.settings.history_selected.remove(&id);
                    }
                    self.toast(format!("{deleted} item dihapus"), false);
                    self.settings.reload_history(&self.core);
                }
                ConfirmAction::ClearHistory => match self.core.history_clear() {
                    Ok(_) => {
                        self.settings.history_selected.clear();
                        self.toast("Riwayat dihapus", false);
                        self.settings.reload_history(&self.core);
                    }
                    Err(error) => self.toast(error.to_string(), true),
                },
            }
        }
    }
}

fn egui_key_name(key: Key) -> Option<&'static str> {
    use egui::Key::*;
    Some(match key {
        A => "A",
        B => "B",
        C => "C",
        D => "D",
        E => "E",
        F => "F",
        G => "G",
        H => "H",
        I => "I",
        J => "J",
        K => "K",
        L => "L",
        M => "M",
        N => "N",
        O => "O",
        P => "P",
        Q => "Q",
        R => "R",
        S => "S",
        T => "T",
        U => "U",
        V => "V",
        W => "W",
        X => "X",
        Y => "Y",
        Z => "Z",
        Num0 => "0",
        Num1 => "1",
        Num2 => "2",
        Num3 => "3",
        Num4 => "4",
        Num5 => "5",
        Num6 => "6",
        Num7 => "7",
        Num8 => "8",
        Num9 => "9",
        Space => "Space",
        Enter => "Enter",
        Tab => "Tab",
        Backspace => "Backspace",
        Delete => "Delete",
        Insert => "Insert",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        _ => return None,
    })
}

fn action_meta(action_id: &str) -> (&'static str, &'static str) {
    match action_id {
        "translate" => ("🌐", "Terjemahkan"),
        "explain" => ("📖", "Jelaskan"),
        "summarize" => ("📝", "Ringkas"),
        "fix_writing" => ("✍️", "Perbaiki Tulisan"),
        "explain_code" => ("🐛", "Jelaskan Kode"),
        "review_code" => ("🔍", "Review Kode"),
        "describe_image" => ("🖼️", "Jelaskan Gambar"),
        "ocr" => ("📄", "Ekstrak Teks"),
        "ask_ai" => ("💬", "Tanya AI"),
        "screen_explain" => ("🖥️", "Jelaskan Layar"),
        "screen_summarize" => ("📝", "Ringkas Layar"),
        "screen_troubleshoot" => ("🛠️", "Cari Masalah"),
        "screen_next" => ("➡️", "Saran Tindakan"),
        "screen_reply" => ("💬", "Buat Balasan"),
        "screen_translate" => ("🌐", "Terjemahkan Layar"),
        "screen_ui_review" => ("🎨", "Review Tampilan"),
        "screen_ask" => ("❓", "Tanya Layar"),
        "follow_up" => ("💬", "Tindak Lanjut"),
        _ => ("⚡", "Aksi AI"),
    }
}
