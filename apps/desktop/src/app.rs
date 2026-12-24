use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use egui::{TextureHandle, ViewportCommand, ViewportId, WindowLevel};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use serde_json::json;
use shortcut_context::WindowInfo;
use tokio_util::sync::CancellationToken;

use shortcut_core::actions::{ActionInfo, FollowUpTurn, RunRequest};
use shortcut_core::config::CustomPrompt;
use shortcut_core::provider::Usage;
use shortcut_core::RunExtras;

use crate::clipboard::ClipboardPayload;
use crate::events::{self, AppEvent};
use crate::theme;

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub error: bool,
    pub expires: Instant,
}

pub struct PopupState {
    pub open: bool,
    pub needs_place: bool,
    pub payload: Option<ClipboardPayload>,
    pub loading: bool,
    pub actions: Vec<ActionInfo>,
    pub content_type: String,
    pub ask_input: String,
    pub lang_open: bool,
    pub pending_action: Option<ActionInfo>,
    pub target_hwnd: isize,
    pub image_texture: Option<TextureHandle>,
    pub image_version: u64,
    pub unfocused_since: Option<Instant>,
    pub ever_focused: bool,
    pub auto_paste: bool,
}

impl Default for PopupState {
    fn default() -> Self {
        Self {
            open: false,
            needs_place: false,
            payload: None,
            loading: false,
            actions: Vec::new(),
            content_type: "text".to_string(),
            ask_input: String::new(),
            lang_open: false,
            pending_action: None,
            target_hwnd: 0,
            image_texture: None,
            image_version: 0,
            unfocused_since: None,
            ever_focused: false,
            auto_paste: false,
        }
    }
}

pub struct ResultState {
    pub open: bool,
    pub needs_place: bool,
    pub pinned: bool,
    pub action_id: String,
    pub action_name: String,
    pub action_icon: String,
    pub app_label: String,
    pub provider: String,
    pub model: String,
    pub request: Option<RunRequest>,
    pub extras: RunExtras,
    pub stream_id: u64,
    pub body_id: u64,
    pub streaming: bool,
    pub follow_up_active: bool,
    pub cancel: Option<CancellationToken>,
    pub full_text: String,
    pub initial_answer: String,
    pub turns: Vec<FollowUpTurn>,
    pub follow_up_question: Option<String>,
    pub follow_up_answer: String,
    pub follow_up_input: String,
    pub error: Option<String>,
    pub cancelled: bool,
    pub usage: Option<Usage>,
    pub started_at: Instant,
    pub elapsed_secs: f32,
    pub target_hwnd: isize,
    pub auto_paste: bool,
    pub is_screen: bool,
    /// Temporarily hidden while the screen capsule is taking its screenshot.
    pub capture_hidden: bool,
}

impl Default for ResultState {
    fn default() -> Self {
        Self {
            open: false,
            needs_place: false,
            pinned: true,
            action_id: String::new(),
            action_name: String::new(),
            action_icon: String::new(),
            app_label: String::new(),
            provider: String::new(),
            model: String::new(),
            request: None,
            extras: RunExtras::default(),
            stream_id: 0,
            body_id: 0,
            streaming: false,
            follow_up_active: false,
            cancel: None,
            full_text: String::new(),
            initial_answer: String::new(),
            turns: Vec::new(),
            follow_up_question: None,
            follow_up_answer: String::new(),
            follow_up_input: String::new(),
            error: None,
            cancelled: false,
            usage: None,
            started_at: Instant::now(),
            elapsed_secs: 0.0,
            target_hwnd: 0,
            auto_paste: false,
            is_screen: false,
            capture_hidden: false,
        }
    }
}

pub enum ScreenPhase {
    Loading {
        app: String,
        app_name: String,
        title: String,
    },
    Ready,
    Denied {
        app: String,
        app_name: String,
    },
    Error(String),
}

pub struct ScreenState {
    pub open: bool,
    pub needs_place: bool,
    pub generation: u64,
    pub target_hwnd: isize,
    pub phase: ScreenPhase,
    pub capture: Option<shortcut_context::ScreenCapture>,
    pub thumb_texture: Option<TextureHandle>,
    pub actions: Vec<CustomPrompt>,
    pub include_image: bool,
    pub ask_input: String,
    pub lang_open: bool,
    pub pending_action: Option<CustomPrompt>,
    pub status_message: Option<(String, Instant)>,
    pub capture_excluded: bool,
}

impl Default for ScreenState {
    fn default() -> Self {
        Self {
            open: false,
            needs_place: false,
            generation: 0,
            target_hwnd: 0,
            phase: ScreenPhase::Error("Tidak ada jendela aktif yang bisa dibaca".to_string()),
            capture: None,
            thumb_texture: None,
            actions: Vec::new(),
            include_image: false,
            ask_input: String::new(),
            lang_open: false,
            pending_action: None,
            status_message: None,
            capture_excluded: false,
        }
    }
}

#[derive(Default)]
pub struct HotkeyIds {
    pub clipboard: Option<u32>,
    pub screen: Option<u32>,
}

struct HotkeyState {
    manager: GlobalHotKeyManager,
    registered: Vec<HotKey>,
}

static HOTKEY_IDS: OnceLock<Arc<Mutex<HotkeyIds>>> = OnceLock::new();
static HOTKEY_HANDLER_INSTALLED: AtomicBool = AtomicBool::new(false);

pub struct DesktopApp {
    pub core: Arc<shortcut_core::App>,
    events_rx: Receiver<AppEvent>,
    pub ctx: Option<egui::Context>,
    icon: Arc<egui::IconData>,
    tray: Option<tray_icon::TrayIcon>,
    hotkeys: Option<HotkeyState>,
    pub popup: PopupState,
    pub result: ResultState,
    pub screen: ScreenState,
    pub settings: crate::ui_settings::SettingsState,
    pub clipboard_generation: u64,
    pub last_target_hwnd: isize,
    pub toast: Option<Toast>,
    root_exposed: bool,
    children_present: bool,
}

impl DesktopApp {
    pub fn new(
        core: Arc<shortcut_core::App>,
        events_rx: Receiver<AppEvent>,
        first_run: bool,
    ) -> Self {
        tracing::info!(
            version = env!("CARGO_PKG_VERSION"),
            "Shortcut AI native starting"
        );
        install_hotkey_handler();
        let icon = Arc::new(theme::load_icon());
        let settings = crate::ui_settings::SettingsState::new(&core);
        let mut app = Self {
            core,
            events_rx,
            ctx: None,
            icon,
            tray: None,
            hotkeys: None,
            popup: PopupState::default(),
            result: ResultState::default(),
            screen: ScreenState::default(),
            settings,
            clipboard_generation: 0,
            last_target_hwnd: 0,
            toast: None,
            root_exposed: false,
            children_present: false,
        };
        if first_run {
            app.open_settings(crate::ui_settings::SettingsSection::General);
        }
        app
    }

    pub fn toast(&mut self, message: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            message: message.into(),
            error,
            expires: Instant::now() + Duration::from_secs(if error { 4 } else { 2 }),
        });
    }

    pub fn open_settings(&mut self, section: crate::ui_settings::SettingsSection) {
        self.settings.open = true;
        self.settings.needs_place = true;
        self.settings.needs_focus = true;
        self.settings.switch_section(section, &self.core);
        self.settings.reload(&self.core);
        self.settings.refresh_providers_with_core(&self.core, false);
    }

    pub fn open_popup(&mut self, ctx: &egui::Context) {
        if self.popup.open {
            tracing::info!("popup hotkey: closing");
            self.popup.open = false;
            return;
        }
        tracing::info!("popup hotkey: opening");
        let settings = self.core.config.settings();
        self.popup.open = true;
        self.popup.needs_place = true;
        self.popup.loading = true;
        self.popup.payload = None;
        self.popup.actions.clear();
        self.popup.ask_input.clear();
        self.popup.lang_open = false;
        self.popup.pending_action = None;
        self.popup.image_texture = None;
        self.popup.unfocused_since = None;
        self.popup.ever_focused = false;
        self.popup.target_hwnd = crate::platform::foreground_window();
        self.popup.auto_paste = settings.auto_paste;
        self.clipboard_generation += 1;
        let generation = self.clipboard_generation;
        std::thread::spawn(move || {
            let payload = crate::clipboard::capture();
            events::send(AppEvent::ClipboardReady {
                generation,
                payload,
            });
        });
        ctx.request_repaint();
    }

    pub fn hide_popup(&mut self) {
        self.popup.open = false;
        self.popup.lang_open = false;
        self.popup.pending_action = None;
    }

    pub fn open_screen(&mut self, ctx: &egui::Context) {
        let settings = self.core.config.settings();
        if !settings.screen_enabled {
            return;
        }
        let hwnd = crate::platform::foreground_window();
        if let Some(info) = shortcut_context::foreground::window_info(hwnd) {
            tracing::info!(hwnd, pid = info.pid, app = %info.app, own = info.pid == std::process::id(), "screen hotkey");
            if info.pid == std::process::id() {
                if self.screen.open {
                    self.screen.open = false;
                    return;
                }
                if self.last_target_hwnd != 0 && self.last_target_hwnd != hwnd {
                    if let Some(target) =
                        shortcut_context::foreground::window_info(self.last_target_hwnd)
                    {
                        if target.pid != std::process::id() {
                            self.start_screen_capture(ctx, target, settings);
                            return;
                        }
                    }
                }
                return;
            }
            self.start_screen_capture(ctx, info, settings);
        } else {
            self.screen.open = true;
            self.screen.needs_place = true;
            self.screen.phase =
                ScreenPhase::Error("Tidak ada jendela aktif yang bisa dibaca".to_string());
        }
        ctx.request_repaint();
    }

    fn start_screen_capture(
        &mut self,
        ctx: &egui::Context,
        info: WindowInfo,
        settings: shortcut_core::config::Settings,
    ) {
        self.screen.generation += 1;
        let generation = self.screen.generation;
        tracing::info!(generation, hwnd = info.hwnd, app = %info.app, "screen capture started");

        // Hide every Shortcut AI window while the target is captured. The
        // capsule is shown only after ScreenReady/Denied/Error arrives, so it
        // can never cover the window it is supposed to read.
        self.screen.open = false;
        self.popup.open = false;
        if self.result.open {
            self.result.capture_hidden = true;
        }
        ctx.request_repaint();

        self.screen.needs_place = true;
        self.screen.target_hwnd = info.hwnd;
        self.screen.phase = ScreenPhase::Loading {
            app: info.app.clone(),
            app_name: info.app_name.clone(),
            title: info.title.clone(),
        };
        self.screen.capture = None;
        self.screen.thumb_texture = None;
        self.screen.actions = self.core.screen_actions();
        self.screen.include_image = false;
        self.screen.ask_input.clear();
        self.screen.lang_open = false;
        self.screen.pending_action = None;
        self.screen.status_message = None;
        self.screen.capture_excluded = false;
        crate::capture::spawn_capture(generation, info.hwnd, info, settings);
    }

    pub fn retry_screen(&mut self, ctx: &egui::Context) {
        let hwnd = self.screen.target_hwnd;
        if hwnd == 0 {
            self.screen.phase =
                ScreenPhase::Error("Tidak ada jendela target untuk dicoba ulang".to_string());
            return;
        }
        match shortcut_context::foreground::window_info(hwnd) {
            Some(info) if info.pid != std::process::id() => {
                let settings = self.core.config.settings();
                self.start_screen_capture(ctx, info, settings);
            }
            _ => {
                self.screen.phase =
                    ScreenPhase::Error("Jendela target sudah tidak tersedia".to_string());
            }
        }
    }

    pub fn deny_screen_app(&mut self) {
        let app_name = match &self.screen.phase {
            ScreenPhase::Denied { app_name, .. } => app_name.clone(),
            ScreenPhase::Ready => self
                .screen
                .capture
                .as_ref()
                .map(|capture| capture.context.app.clone())
                .unwrap_or_default(),
            _ => return,
        };
        if app_name.is_empty() {
            return;
        }
        let mut settings = self.core.config.settings();
        if !settings
            .screen_denylist
            .iter()
            .any(|value| value.eq_ignore_ascii_case(&app_name))
        {
            settings.screen_denylist.push(app_name);
        }
        let patch = json!({ "screen_denylist": settings.screen_denylist });
        if let Err(error) = self.apply_settings_patch(patch) {
            self.toast(error, true);
        }
        self.screen.open = false;
    }

    pub fn apply_settings_patch(&mut self, patch: serde_json::Value) -> Result<(), String> {
        let before = self.core.config.settings();
        self.core
            .update_settings(patch)
            .map_err(|err| err.to_string())?;
        let after = self.core.config.settings();
        let hotkeys_changed = before.hotkey != after.hotkey
            || before.screen_hotkey != after.screen_hotkey
            || before.screen_enabled != after.screen_enabled;
        if before.autostart != after.autostart {
            if let Err(error) = crate::platform::set_autostart(after.autostart) {
                let _ = self
                    .core
                    .update_settings(json!({ "autostart": before.autostart }));
                self.settings.reload(&self.core);
                return Err(format!("Gagal mengatur autostart: {error}"));
            }
        }
        if before.theme != after.theme {
            if let Some(ctx) = &self.ctx {
                theme::apply(ctx, &after.theme);
                ctx.request_repaint();
            }
        }
        if hotkeys_changed {
            if let Err(err) =
                self.register_hotkeys(&after.hotkey, &after.screen_hotkey, after.screen_enabled)
            {
                let _ = self.core.update_settings(json!({
                    "hotkey": before.hotkey,
                    "screen_hotkey": before.screen_hotkey,
                    "screen_enabled": before.screen_enabled,
                }));
                let _ = self.register_hotkeys(
                    &before.hotkey,
                    &before.screen_hotkey,
                    before.screen_enabled,
                );
                return Err(format!(
                    "Pintasan tidak bisa didaftarkan (mungkin dipakai aplikasi lain): {err}"
                ));
            }
        }
        if let Some(tray) = &self.tray {
            let _ = tray.set_tooltip(Some(tray_tooltip(&after)));
        }
        self.settings.reload(&self.core);
        Ok(())
    }

    pub fn execute_popup_action(
        &mut self,
        ctx: &egui::Context,
        action: &ActionInfo,
        target_lang: Option<String>,
        user_prompt: Option<String>,
    ) {
        let Some(payload) = self.popup.payload.clone() else {
            return;
        };
        let request = RunRequest {
            action_id: action.id.clone(),
            content: payload.text.clone(),
            image_base64: payload.image_base64.clone(),
            image_mime_type: payload.image_mime_type.clone(),
            target_lang,
            user_prompt,
            provider: None,
            model: None,
            screen: None,
        };
        let target_hwnd = self.popup.target_hwnd;
        self.start_action(
            ctx,
            request,
            action.name.clone(),
            action.icon.clone(),
            String::new(),
            RunExtras::default(),
            target_hwnd,
            false,
        );
    }

    pub fn execute_ask_ai(&mut self, ctx: &egui::Context, prompt: String) {
        let Some(payload) = self.popup.payload.clone() else {
            return;
        };
        let request = RunRequest {
            action_id: "ask_ai".to_string(),
            content: payload.text.clone(),
            image_base64: payload.image_base64.clone(),
            image_mime_type: payload.image_mime_type.clone(),
            target_lang: None,
            user_prompt: Some(prompt),
            provider: None,
            model: None,
            screen: None,
        };
        let target_hwnd = self.popup.target_hwnd;
        self.start_action(
            ctx,
            request,
            "Tanya AI".to_string(),
            "💬".to_string(),
            String::new(),
            RunExtras::default(),
            target_hwnd,
            false,
        );
    }

    pub fn execute_screen_action(
        &mut self,
        ctx: &egui::Context,
        action: &CustomPrompt,
        user_prompt: Option<String>,
        target_lang: Option<String>,
    ) {
        let Some(capture) = self.screen.capture.clone() else {
            return;
        };
        let settings = self.core.config.settings();
        let include_image = action.needs_vision || self.screen.include_image;
        let mut request = RunRequest {
            action_id: action.id.clone(),
            content: String::new(),
            image_base64: None,
            image_mime_type: Some("image/jpeg".to_string()),
            target_lang,
            user_prompt,
            provider: None,
            model: None,
            screen: Some(crate::capture::to_core_context(&capture.context)),
        };
        if include_image {
            let Some(image) = capture.image.as_ref() else {
                self.screen.phase = ScreenPhase::Error("Gambar layar tidak tersedia".to_string());
                return;
            };
            let Some(encoded) = crate::capture::encode_full_jpeg(image) else {
                self.screen.phase = ScreenPhase::Error("Gagal mengompres gambar layar".to_string());
                return;
            };
            request.image_base64 = Some(encoded);
        }
        let extras = RunExtras {
            thumb_jpeg: if settings.store_screen_thumb {
                capture.thumb_jpeg.clone()
            } else {
                None
            },
        };
        let label = format!("{} · {}", capture.context.app_name, capture.context.title);
        let target_hwnd = self.screen.target_hwnd;
        self.start_action(
            ctx,
            request,
            action.name.clone(),
            action.icon.clone(),
            label,
            extras,
            target_hwnd,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_action(
        &mut self,
        ctx: &egui::Context,
        request: RunRequest,
        action_name: String,
        action_icon: String,
        app_label: String,
        extras: RunExtras,
        target_hwnd: isize,
        is_screen: bool,
    ) {
        if let Some(old) = self.result.cancel.take() {
            old.cancel();
        }
        self.popup.open = false;
        self.screen.open = false;
        let settings = self.core.config.settings();
        self.result.open = true;
        self.result.capture_hidden = false;
        self.result.needs_place = true;
        self.result.action_id = request.action_id.clone();
        self.result.action_name = action_name;
        self.result.action_icon = action_icon;
        self.result.app_label = app_label;
        if !is_screen {
            self.result.app_label.clear();
        }
        self.result.provider.clear();
        self.result.model.clear();
        self.result.request = Some(request.clone());
        self.result.extras = extras.clone();
        self.result.streaming = true;
        self.result.follow_up_active = false;
        self.result.full_text.clear();
        self.result.initial_answer.clear();
        self.result.turns.clear();
        self.result.follow_up_question = None;
        self.result.follow_up_answer.clear();
        self.result.follow_up_input.clear();
        self.result.error = None;
        self.result.cancelled = false;
        self.result.usage = None;
        self.result.started_at = Instant::now();
        self.result.elapsed_secs = 0.0;
        self.result.target_hwnd = target_hwnd;
        self.result.auto_paste = settings.auto_paste;
        self.result.is_screen = is_screen;
        self.result.body_id += 1;
        self.result.stream_id += 1;
        let stream_id = self.result.stream_id;
        let cancel = CancellationToken::new();
        self.result.cancel = Some(cancel.clone());
        let core = self.core.clone();
        events::runtime().spawn(async move {
            let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
            let task_core = core.clone();
            let task_request = request.clone();
            let task_cancel = cancel.clone();
            let task_extras = extras.clone();
            let task = tokio::spawn(async move {
                task_core
                    .stream_action(&task_request, tx, &task_cancel, &task_extras)
                    .await
            });
            while let Some(chunk) = rx.recv().await {
                events::send(AppEvent::StreamChunk {
                    id: stream_id,
                    text: chunk,
                });
            }
            match task.await {
                Ok(Ok(outcome)) => events::send(AppEvent::StreamDone {
                    id: stream_id,
                    outcome,
                }),
                Ok(Err(error)) => events::send(AppEvent::StreamError {
                    id: stream_id,
                    message: error.to_string(),
                }),
                Err(error) => events::send(AppEvent::StreamError {
                    id: stream_id,
                    message: format!("task gagal: {error}"),
                }),
            }
        });
        ctx.request_repaint();
    }

    pub fn send_follow_up(&mut self, ctx: &egui::Context) {
        let question = self.result.follow_up_input.trim().to_string();
        if question.is_empty() || self.result.streaming {
            return;
        }
        let Some(mut request) = self.result.request.clone() else {
            return;
        };
        if !self.result.provider.is_empty() {
            request.provider = Some(self.result.provider.clone());
        }
        if !self.result.model.is_empty() {
            request.model = Some(self.result.model.clone());
        }
        if let Some(old) = self.result.cancel.take() {
            old.cancel();
        }
        self.result.follow_up_input.clear();
        self.result.follow_up_question = Some(question.clone());
        self.result.follow_up_answer.clear();
        self.result.follow_up_active = true;
        self.result.streaming = true;
        self.result.error = None;
        self.result.cancelled = false;
        self.result
            .full_text
            .push_str(&format!("\n\n---\n\n**Tanya:** {question}\n\n"));
        self.result.stream_id += 1;
        let stream_id = self.result.stream_id;
        let cancel = CancellationToken::new();
        self.result.cancel = Some(cancel.clone());
        let core = self.core.clone();
        let initial_answer = self.result.initial_answer.clone();
        let turns = self.result.turns.clone();
        let extras = self.result.extras.clone();
        events::runtime().spawn(async move {
            let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
            let task_core = core.clone();
            let task_request = request.clone();
            let task_cancel = cancel.clone();
            let task_initial = initial_answer.clone();
            let task_turns = turns.clone();
            let task_prompt = question.clone();
            let task_extras = extras.clone();
            let task = tokio::spawn(async move {
                task_core
                    .stream_follow_up(
                        &task_request,
                        &task_initial,
                        &task_turns,
                        &task_prompt,
                        tx,
                        &task_cancel,
                        &task_extras,
                    )
                    .await
            });
            while let Some(chunk) = rx.recv().await {
                events::send(AppEvent::StreamChunk {
                    id: stream_id,
                    text: chunk,
                });
            }
            match task.await {
                Ok(Ok(outcome)) => events::send(AppEvent::StreamDone {
                    id: stream_id,
                    outcome,
                }),
                Ok(Err(error)) => events::send(AppEvent::StreamError {
                    id: stream_id,
                    message: error.to_string(),
                }),
                Err(error) => events::send(AppEvent::StreamError {
                    id: stream_id,
                    message: format!("task gagal: {error}"),
                }),
            }
        });
        ctx.request_repaint();
    }

    pub fn cancel_stream(&mut self) {
        if let Some(cancel) = self.result.cancel.take() {
            cancel.cancel();
        }
        self.result.streaming = false;
        self.result.follow_up_active = false;
        self.result.cancelled = true;
        self.result.error = Some("Dibatalkan. Klik Coba lagi untuk mengulang.".to_string());
    }

    pub fn retry_result(&mut self, ctx: &egui::Context) {
        let Some(request) = self.result.request.clone() else {
            return;
        };
        let action_name = self.result.action_name.clone();
        let action_icon = self.result.action_icon.clone();
        let app_label = self.result.app_label.clone();
        let extras = self.result.extras.clone();
        let target = self.result.target_hwnd;
        let is_screen = self.result.is_screen;
        self.start_action(
            ctx,
            request,
            action_name,
            action_icon,
            app_label,
            extras,
            target,
            is_screen,
        );
    }

    fn ensure_tray_and_hotkeys(&mut self, ctx: &egui::Context) {
        let _ = ctx;
        self.ensure_tray();
        self.ensure_hotkeys();
    }

    fn ensure_tray(&mut self) {
        if self.tray.is_some() {
            return;
        }
        use tray_icon::menu::{Menu, MenuEvent, MenuItem};
        use tray_icon::{TrayIconBuilder, TrayIconEvent};

        let menu = Menu::new();
        let screen_item = MenuItem::new("Baca Layar", true, None);
        let settings_item = MenuItem::new("Pengaturan", true, None);
        let quit_item = MenuItem::new("Keluar dari Shortcut AI", true, None);
        let _ = menu.append_items(&[&screen_item, &settings_item, &quit_item]);
        let screen_id = screen_item.id().clone();
        let settings_id = settings_item.id().clone();
        let quit_id = quit_item.id().clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            if event.id == screen_id {
                events::send(AppEvent::TrayScreen);
            } else if event.id == settings_id {
                events::send(AppEvent::TraySettings);
            } else if event.id == quit_id {
                events::send(AppEvent::TrayQuit);
            }
        })));
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            if matches!(event, TrayIconEvent::DoubleClick { .. }) {
                events::send(AppEvent::TraySettings);
            }
        }));

        let settings = self.core.config.settings();
        let tooltip = tray_tooltip(&settings);
        let mut builder = TrayIconBuilder::new()
            .with_id("main")
            .with_menu(Box::new(menu))
            .with_tooltip(tooltip)
            .with_menu_on_left_click(false);
        if let Some(icon) = theme::load_tray_icon() {
            builder = builder.with_icon(icon);
        }
        match builder.build() {
            Ok(tray) => self.tray = Some(tray),
            Err(error) => tracing::warn!(?error, "failed to create tray icon"),
        }
    }

    fn ensure_hotkeys(&mut self) {
        if self.hotkeys.is_some() {
            return;
        }
        let manager = match GlobalHotKeyManager::new() {
            Ok(manager) => manager,
            Err(error) => {
                tracing::error!(?error, "failed to create global hotkey manager");
                return;
            }
        };
        self.hotkeys = Some(HotkeyState {
            manager,
            registered: Vec::new(),
        });
        let settings = self.core.config.settings();
        if let Err(error) = self.register_hotkeys(
            &settings.hotkey,
            &settings.screen_hotkey,
            settings.screen_enabled,
        ) {
            tracing::warn!(?error, "configured hotkeys unavailable; trying defaults");
            let clipboard = "CommandOrControl+Shift+Q";
            let screen = "CommandOrControl+Shift+S";
            if self
                .register_hotkeys(clipboard, screen, settings.screen_enabled)
                .is_ok()
            {
                let _ = self.core.update_settings(json!({
                    "hotkey": clipboard,
                    "screen_hotkey": screen,
                }));
                self.settings.reload(&self.core);
            } else {
                tracing::error!("default hotkeys could not be registered");
            }
        }
    }

    fn register_hotkeys(
        &mut self,
        clipboard: &str,
        screen: &str,
        screen_enabled: bool,
    ) -> Result<(), String> {
        let clipboard_key = parse_hotkey(clipboard)?;
        let screen_key = if screen_enabled {
            let key = parse_hotkey(screen)?;
            if key == clipboard_key {
                return Err("Hotkey layar harus berbeda dari hotkey clipboard".to_string());
            }
            Some(key)
        } else {
            None
        };
        let Some(state) = self.hotkeys.as_mut() else {
            return Err("hotkey manager unavailable".to_string());
        };
        let previous = state.registered.clone();
        for hotkey in state.registered.drain(..) {
            let _ = state.manager.unregister(hotkey);
        }
        let register_all = || -> Result<Vec<HotKey>, String> {
            let mut registered = Vec::new();
            state
                .manager
                .register(clipboard_key)
                .map_err(|err| err.to_string())?;
            registered.push(clipboard_key);
            if let Some(key) = screen_key {
                if let Err(err) = state.manager.register(key) {
                    for done in &registered {
                        let _ = state.manager.unregister(*done);
                    }
                    return Err(err.to_string());
                }
                registered.push(key);
            }
            Ok(registered)
        };
        match register_all() {
            Ok(registered) => {
                state.registered = registered;
            }
            Err(error) => {
                for hotkey in previous {
                    if state.manager.register(hotkey).is_ok() {
                        state.registered.push(hotkey);
                    }
                }
                return Err(error);
            }
        }
        let ids = HOTKEY_IDS.get().cloned().unwrap_or_default();
        let mut guard = ids.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.clipboard = Some(clipboard_key.id());
        guard.screen = screen_key.map(|key| key.id());
        Ok(())
    }
}

fn parse_hotkey(setting: &str) -> Result<HotKey, String> {
    let normalized = setting.replace("CommandOrControl", "CmdOrCtrl");
    normalized.parse::<HotKey>().map_err(|err| format!("{err}"))
}

fn pretty_hotkey(hotkey: &str) -> String {
    hotkey
        .replace("CommandOrControl", "Ctrl")
        .replace("Control", "Ctrl")
        .replace("Command", "Ctrl")
}

fn tray_tooltip(settings: &shortcut_core::config::Settings) -> String {
    let mut tooltip = format!("Shortcut AI — {}", pretty_hotkey(&settings.hotkey));
    if settings.screen_enabled {
        tooltip.push_str(" / ");
        tooltip.push_str(&pretty_hotkey(&settings.screen_hotkey));
    }
    tooltip
}

fn install_hotkey_handler() {
    let ids = HOTKEY_IDS
        .get_or_init(|| Arc::new(Mutex::new(HotkeyIds::default())))
        .clone();
    if HOTKEY_HANDLER_INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if !matches!(event.state, HotKeyState::Pressed) {
            return;
        }
        let guard = ids.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.clipboard == Some(event.id) {
            drop(guard);
            events::send(AppEvent::HotkeyClipboard);
        } else if guard.screen == Some(event.id) {
            drop(guard);
            events::send(AppEvent::HotkeyScreen);
        }
    }));
}

pub fn place_near_cursor(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    offset_y: f32,
) -> egui::Pos2 {
    let ppp = ctx.pixels_per_point().max(1.0);
    let (cursor_x, cursor_y) = crate::platform::cursor_position();
    let (left, top, right, bottom) = crate::platform::work_area_at(cursor_x, cursor_y);
    place_in_work_area(
        cursor_x, cursor_y, left, top, right, bottom, ppp, width, height, offset_y,
    )
}

/// Pure placement math (physical work-area pixels in, logical points out) so
/// multi-monitor / DPI behavior can be unit tested without a real desktop.
#[allow(clippy::too_many_arguments)]
pub fn place_in_work_area(
    cursor_x: i32,
    cursor_y: i32,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    ppp: f32,
    width: f32,
    height: f32,
    offset_y: f32,
) -> egui::Pos2 {
    let to_points = |value: i32| value as f32 / ppp;
    let cx = to_points(cursor_x);
    let cy = to_points(cursor_y);
    let left = to_points(left);
    let top = to_points(top);
    let right = to_points(right);
    let bottom = to_points(bottom);

    let mut x = cx - 12.0;
    let mut y = cy + offset_y;
    if x + width > right - 8.0 {
        x = right - width - 8.0;
    }
    if y + height > bottom - 8.0 {
        y = cy - height - offset_y;
    }
    x = x.max(left + 8.0);
    y = y.max(top + 8.0);
    egui::pos2(x, y)
}

impl DesktopApp {
    fn process_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events_rx.try_recv() {
            match event {
                AppEvent::HotkeyClipboard => self.open_popup(ctx),
                AppEvent::HotkeyScreen | AppEvent::TrayScreen => self.open_screen(ctx),
                AppEvent::TraySettings => {
                    self.open_settings(crate::ui_settings::SettingsSection::General)
                }
                AppEvent::TrayQuit => {
                    self.shutdown(ctx);
                    return;
                }
                AppEvent::ClipboardReady {
                    generation,
                    payload,
                } => {
                    if generation != self.clipboard_generation || !self.popup.open {
                        continue;
                    }
                    let detected = self.core.detect(&payload.text, payload.has_image);
                    self.popup.actions = detected.available_actions;
                    self.popup.content_type = detected.content_type;
                    self.popup.loading = false;
                    self.popup.image_version += 1;
                    self.popup.image_texture = payload
                        .image_base64
                        .as_deref()
                        .and_then(|b64| theme::texture_from_base64(ctx, b64, "popup-image"));
                    self.popup.payload = Some(payload);
                    self.popup.needs_place = true;
                }
                AppEvent::ClipboardError(message) => {
                    self.popup.loading = false;
                    self.toast(format!("Clipboard gagal dibaca: {message}"), true);
                }
                AppEvent::ScreenCaptured { generation } => {
                    // Show the loading capsule only after the screenshot was
                    // taken, so the window never covers the capture target.
                    if generation == self.screen.generation {
                        self.screen.open = true;
                        self.screen.needs_place = true;
                    }
                }
                AppEvent::ScreenReady {
                    generation,
                    hwnd,
                    capture,
                } => {
                    tracing::info!(generation, hwnd, "screen ready event");
                    if generation != self.screen.generation {
                        continue;
                    }
                    self.result.capture_hidden = false;
                    self.last_target_hwnd = hwnd;
                    self.screen.target_hwnd = hwnd;
                    self.screen.open = true;
                    self.screen.needs_place = true;
                    self.screen.thumb_texture = capture
                        .thumb_jpeg
                        .as_deref()
                        .and_then(|jpeg| theme::texture_from_bytes(ctx, jpeg, "screen-thumb"));
                    self.screen.capture = Some(capture);
                    self.screen.phase = ScreenPhase::Ready;
                    self.popup.open = false;
                }
                AppEvent::ScreenDenied {
                    generation,
                    hwnd,
                    app,
                    app_name,
                } => {
                    if generation != self.screen.generation {
                        continue;
                    }
                    self.result.capture_hidden = false;
                    self.last_target_hwnd = hwnd;
                    self.screen.target_hwnd = hwnd;
                    self.screen.open = true;
                    self.screen.needs_place = true;
                    self.screen.capture = None;
                    self.screen.phase = ScreenPhase::Denied { app, app_name };
                }
                AppEvent::ScreenError {
                    generation,
                    hwnd,
                    message,
                } => {
                    tracing::info!(generation, hwnd, message = %message, "screen error event");
                    if generation != self.screen.generation {
                        continue;
                    }
                    self.result.capture_hidden = false;
                    self.last_target_hwnd = hwnd;
                    self.screen.target_hwnd = hwnd;
                    self.screen.open = true;
                    self.screen.needs_place = true;
                    self.screen.capture = None;
                    self.screen.phase = ScreenPhase::Error(message);
                }
                AppEvent::StreamChunk { id, text } => {
                    if id != self.result.stream_id {
                        continue;
                    }
                    if self.result.follow_up_active {
                        self.result.follow_up_answer.push_str(&text);
                    }
                    self.result.full_text.push_str(&text);
                    if self.result.full_text.chars().count() > 200_000 {
                        if let Some(cancel) = self.result.cancel.take() {
                            cancel.cancel();
                        }
                        self.result.streaming = false;
                        self.result.follow_up_active = false;
                        self.result.error =
                            Some("Jawaban dipotong: melebihi batas 200.000 karakter.".to_string());
                    }
                }
                AppEvent::StreamDone { id, outcome } => {
                    if id != self.result.stream_id {
                        continue;
                    }
                    self.result.streaming = false;
                    self.result.cancel = None;
                    self.result.provider = outcome.provider.clone();
                    self.result.model = outcome.model.clone();
                    self.result.usage = outcome.usage.clone();
                    self.result.elapsed_secs = self.result.started_at.elapsed().as_secs_f32();
                    let was_follow_up = self.result.follow_up_active;
                    if was_follow_up {
                        let question = self.result.follow_up_question.take().unwrap_or_default();
                        let answer = std::mem::take(&mut self.result.follow_up_answer);
                        self.result.turns.push(FollowUpTurn { question, answer });
                        self.result.follow_up_active = false;
                    } else {
                        self.result.initial_answer = self.result.full_text.clone();
                    }
                    if self.result.auto_paste && !was_follow_up {
                        let text = outcome.text.clone();
                        let target = self.result.target_hwnd;
                        if !text.trim().is_empty() {
                            let _ = crate::clipboard::copy_text(&text);
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(300));
                                crate::platform::paste_to_window(target);
                            });
                        }
                    }
                }
                AppEvent::StreamError { id, message } => {
                    if id != self.result.stream_id {
                        continue;
                    }
                    self.result.streaming = false;
                    self.result.cancel = None;
                    self.result.elapsed_secs = self.result.started_at.elapsed().as_secs_f32();
                    if self.result.cancelled || message == "cancelled" {
                        self.result.cancelled = false;
                        if self.result.error.is_none() {
                            self.result.error =
                                Some("Dibatalkan. Klik Coba lagi untuk mengulang.".to_string());
                        }
                    } else if self.result.follow_up_active {
                        self.result.follow_up_active = false;
                        let question = self.result.follow_up_question.take().unwrap_or_default();
                        let answer = std::mem::take(&mut self.result.follow_up_answer);
                        self.result.turns.push(FollowUpTurn { question, answer });
                        self.result
                            .full_text
                            .push_str(&format!("\n\n> Gagal: {message}\n\n"));
                    } else {
                        self.result.error = Some(message);
                    }
                }
                AppEvent::ProvidersReady(statuses) => {
                    self.settings.providers_ready(statuses);
                }
                AppEvent::Update {
                    status,
                    progress,
                    finished,
                    exit,
                } => {
                    self.settings.update_status = status;
                    self.settings.update_progress = progress;
                    self.settings.update_busy = !finished;
                    if exit {
                        self.shutdown(ctx);
                        return;
                    }
                }
                AppEvent::UpdateChecked(result) => {
                    self.settings.update_busy = false;
                    self.settings.update_progress = None;
                    match result {
                        Ok(Some(info)) => {
                            self.settings.update_status =
                                format!("Versi {} tersedia.", info.version);
                            self.settings.update_available = Some(info);
                        }
                        Ok(None) => {
                            self.settings.update_available = None;
                            self.settings.update_status = format!(
                                "Kamu sudah memakai versi terbaru ({}).",
                                env!("CARGO_PKG_VERSION")
                            );
                        }
                        Err(error) => {
                            self.settings.update_available = None;
                            self.settings.update_status =
                                format!("Gagal memeriksa pembaruan: {error}");
                        }
                    }
                }
            }
        }
    }

    fn shutdown(&mut self, ctx: &egui::Context) {
        if self.core.config.settings().clear_history_on_exit {
            let _ = self.core.history.clear_all();
        }
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Whether any native child viewport should currently be on screen.
    fn has_visible_window(&self) -> bool {
        self.settings.open
            || self.popup.open
            || self.screen.open
            || (self.result.open && !self.result.capture_hidden)
    }

    fn tick(&mut self, ctx: &egui::Context) {
        self.ensure_tray_and_hotkeys(ctx);
        if let Some(toast) = &self.toast {
            if Instant::now() >= toast.expires {
                self.toast = None;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(toast.expires.saturating_duration_since(Instant::now()));
            }
        }
        let any_visible = self.has_visible_window();
        // Immediate viewports can only be created during a full egui pass. The
        // hidden 1x1 root briefly exposes itself when there is no child window
        // yet, then hides again as soon as the child has been rendered.
        if any_visible && !self.children_present && !self.root_exposed {
            tracing::info!("exposing root viewport to create child windows");
            self.root_exposed = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.request_repaint();
        }
        if self.popup.open || self.result.streaming || self.settings.update_busy {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if let Some(screen) = &self.screen.status_message {
            if screen.1.elapsed().as_secs() > 2 {
                self.screen.status_message = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    fn draw_viewports(&mut self, ctx: &egui::Context) {
        if self.settings.open {
            let mut builder = egui::ViewportBuilder::default()
                .with_title("Shortcut AI — Pengaturan")
                .with_inner_size([980.0, 700.0])
                .with_min_inner_size([840.0, 580.0])
                .with_decorations(false)
                .with_resizable(true)
                .with_active(true)
                .with_icon(self.icon.clone());
            if self.settings.needs_place {
                let (cursor_x, cursor_y) = crate::platform::cursor_position();
                let (left, top, right, bottom) = crate::platform::work_area_at(cursor_x, cursor_y);
                let ppp = ctx.pixels_per_point().max(1.0);
                let center_x = ((left + right) as f32 / 2.0) / ppp - 490.0;
                let center_y = ((top + bottom) as f32 / 2.0) / ppp - 350.0;
                builder = builder.with_position(egui::pos2(center_x.max(20.0), center_y.max(20.0)));
                self.settings.needs_place = false;
            }
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("shortcut-settings"),
                builder,
                |ui, _class| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.settings.open = false;
                    }
                    if self.settings.needs_focus {
                        self.settings.needs_focus = false;
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::Minimized(false));
                        ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
                    }
                    self.draw_settings(ui);
                },
            );
        }

        if self.popup.open {
            let mut builder = egui::ViewportBuilder::default()
                .with_title("Shortcut AI")
                .with_inner_size([380.0, 520.0])
                .with_resizable(false)
                .with_decorations(false)
                .with_always_on_top()
                .with_taskbar(false)
                .with_active(true)
                .with_icon(self.icon.clone());
            if self.popup.needs_place {
                let pos = place_near_cursor(ctx, 380.0, 520.0, 14.0);
                builder = builder.with_position(pos);
                self.popup.needs_place = false;
            }
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("shortcut-popup"),
                builder,
                |ui, _class| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.popup.open = false;
                    }
                    self.draw_popup(ui);
                },
            );
        }

        if self.result.open && !self.result.capture_hidden {
            let level = if self.result.pinned {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            };
            let mut builder = egui::ViewportBuilder::default()
                .with_title("Shortcut AI — Hasil")
                .with_inner_size([580.0, 540.0])
                .with_min_inner_size([380.0, 360.0])
                .with_decorations(false)
                .with_resizable(true)
                .with_window_level(level)
                .with_taskbar(false)
                .with_active(true)
                .with_icon(self.icon.clone());
            if self.result.needs_place {
                let pos = place_near_cursor(ctx, 580.0, 540.0, 18.0);
                builder = builder.with_position(pos);
                self.result.needs_place = false;
            }
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("shortcut-result"),
                builder,
                |ui, _class| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        if let Some(cancel) = self.result.cancel.take() {
                            cancel.cancel();
                        }
                        self.result.open = false;
                    }
                    self.draw_result(ui);
                },
            );
        }

        if self.screen.open {
            let mut builder = egui::ViewportBuilder::default()
                .with_title("Shortcut AI — Layar")
                .with_inner_size([400.0, 660.0])
                .with_min_inner_size([360.0, 580.0])
                .with_decorations(false)
                .with_resizable(true)
                .with_always_on_top()
                .with_taskbar(false)
                .with_active(true)
                .with_icon(self.icon.clone());
            if self.screen.needs_place {
                let pos = place_near_cursor(ctx, 400.0, 660.0, 14.0);
                builder = builder.with_position(pos);
                self.screen.needs_place = false;
            }
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("shortcut-screen"),
                builder,
                |ui, _class| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.screen.open = false;
                    }
                    self.draw_screen(ui);
                },
            );
        }
    }
}

impl eframe::App for DesktopApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
            events::set_ui_ctx(ctx.clone());
        }
        if self.core.config.settings().theme == "system" && theme::system_scheme_changed(ctx) {
            theme::apply(ctx, "system");
            ctx.request_repaint();
        }
        self.process_events(ctx);
        if let Some((request, action_name, action_icon)) = self.settings.pending_rerun.take() {
            self.settings.open = false;
            self.settings.history_detail = None;
            self.start_action(
                ctx,
                request,
                action_name,
                action_icon,
                String::new(),
                shortcut_core::RunExtras::default(),
                0,
                false,
            );
        }
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
            events::set_ui_ctx(ctx.clone());
        }
        self.draw_viewports(&ctx);
        let any_visible = self.has_visible_window();
        self.children_present = any_visible;
        if self.root_exposed {
            tracing::info!(any_visible, "root ui pass complete; hiding root viewport");
            self.root_exposed = false;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::bg().to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        if self.core.config.settings().clear_history_on_exit {
            let _ = self.core.history.clear_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::place_in_work_area;

    #[test]
    fn popup_flips_above_and_clamps_inside_work_area() {
        // 1366x768 monitor, cursor near bottom right
        let pos = place_in_work_area(1350, 740, 0, 0, 1366, 728, 1.0, 380.0, 520.0, 14.0);
        assert!(pos.x >= 8.0);
        assert!(pos.x + 380.0 <= 1366.0 - 8.0 + 0.01);
        assert!(pos.y >= 8.0);
        assert!(pos.y + 520.0 <= 768.0);
        assert!(pos.y < 740.0, "window must flip above a bottom-edge cursor");
    }

    #[test]
    fn popup_respects_secondary_monitor_origin_and_scaling() {
        // Secondary monitor left of the primary has negative coordinates; 150% DPI.
        let pos = place_in_work_area(-200, 100, -1920, 0, 0, 1040, 1.5, 380.0, 520.0, 14.0);
        assert!(pos.x >= -1920.0 / 1.5 + 8.0);
        assert!(pos.x + 380.0 <= 8.0);
        assert!(pos.y >= 8.0);
        assert!(pos.y + 520.0 <= 1040.0 / 1.5);
    }

    #[test]
    fn popup_clamps_when_larger_than_work_area() {
        let pos = place_in_work_area(200, 200, 0, 0, 320, 240, 1.0, 380.0, 520.0, 14.0);
        assert_eq!(pos.x, 8.0);
        assert_eq!(pos.y, 8.0);
    }
}
