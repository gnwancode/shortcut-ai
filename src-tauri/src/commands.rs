//! Tauri commands — the only surface the renderer can call.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use shortcut_core::actions::{DetectResult, FollowUpTurn, RunOutcome, RunRequest};
use shortcut_core::config::CustomPrompt;
use shortcut_core::history::{HistoryDetail, HistoryItem};
use shortcut_core::provider::{ProviderStatus, Usage};
use shortcut_core::{App as CoreApp, RunExtras};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tokio_util::sync::CancellationToken;

use crate::screen;
use crate::state::{
    ActionPayload, AppState, ClipboardPayload, ScreenActionPayload, ScreenActionView, ScreenView,
};
use crate::{platform, windows};

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    Chunk {
        text: String,
    },
    Done {
        text: String,
        provider: String,
        model: String,
        usage: Option<Usage>,
    },
    Error {
        message: String,
    },
}

// --- Settings / prompts -----------------------------------------------------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Value {
    state.core.settings_view()
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: Value,
) -> Result<Value, String> {
    let before = state.core.config.settings();
    let view = state
        .core
        .update_settings(patch)
        .map_err(|err| err.to_string())?;
    let after = state.core.config.settings();

    let hotkeys_changed = before.hotkey != after.hotkey
        || before.screen_hotkey != after.screen_hotkey
        || before.screen_enabled != after.screen_enabled;

    if hotkeys_changed
        && !crate::register_hotkeys(
            &app,
            &after.hotkey,
            &after.screen_hotkey,
            after.screen_enabled,
        )
    {
        let _ = crate::register_hotkeys(
            &app,
            &before.hotkey,
            &before.screen_hotkey,
            before.screen_enabled,
        );
        let _ = state.core.update_settings(json!({
            "hotkey": before.hotkey,
            "screen_hotkey": before.screen_hotkey,
            "screen_enabled": before.screen_enabled,
        }));
        return Err(
            "Pintasan tidak bisa didaftarkan (mungkin dipakai aplikasi lain). Coba Ctrl+Alt+S atau Ctrl+Shift+Space."
                .to_string(),
        );
    }

    Ok(view)
}

#[tauri::command]
pub fn get_auto_paste(state: State<'_, AppState>) -> bool {
    state.core.config.settings().auto_paste
}

#[tauri::command]
pub fn get_prompts(state: State<'_, AppState>) -> Vec<CustomPrompt> {
    state.core.prompts()
}

#[tauri::command]
pub fn create_prompt(
    state: State<'_, AppState>,
    prompt: CustomPrompt,
) -> Result<Vec<CustomPrompt>, String> {
    let mut prompts = state.core.prompts();
    if prompts.iter().any(|existing| existing.id == prompt.id) {
        return Err(format!("Prompt with id '{}' already exists", prompt.id));
    }
    prompts.push(prompt);
    state
        .core
        .save_prompts(prompts)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn update_prompt(
    state: State<'_, AppState>,
    prompt_id: String,
    prompt: CustomPrompt,
) -> Result<Vec<CustomPrompt>, String> {
    let mut prompts = state.core.prompts();
    let Some(index) = prompts.iter().position(|existing| existing.id == prompt_id) else {
        return Err(format!("Prompt '{prompt_id}' not found"));
    };
    prompts[index] = prompt;
    state
        .core
        .save_prompts(prompts)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn delete_prompt(
    state: State<'_, AppState>,
    prompt_id: String,
) -> Result<Vec<CustomPrompt>, String> {
    let mut prompts = state.core.prompts();
    let Some(index) = prompts.iter().position(|existing| existing.id == prompt_id) else {
        return Err(format!("Prompt '{prompt_id}' not found"));
    };
    prompts.remove(index);
    state
        .core
        .save_prompts(prompts)
        .map_err(|err| err.to_string())
}

// --- Actions ----------------------------------------------------------------

#[tauri::command]
pub fn detect_content(
    state: State<'_, AppState>,
    content: String,
    has_image: bool,
) -> DetectResult {
    state.core.detect(&content, has_image)
}

#[tauri::command]
pub async fn get_providers(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<Vec<ProviderStatus>, String> {
    Ok(state.core.provider_statuses(force.unwrap_or(false)).await)
}

#[tauri::command]
pub fn get_clipboard_payload(state: State<'_, AppState>) -> Option<ClipboardPayload> {
    state
        .clipboard_payload
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
}

#[tauri::command]
pub fn get_action_payload(state: State<'_, AppState>) -> Option<ActionPayload> {
    state
        .action_payload
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
}

#[tauri::command]
pub async fn execute_action(app: AppHandle, data: ActionPayload) {
    windows::show_result(&app, data);
}

#[tauri::command]
pub async fn run_action(
    state: State<'_, AppState>,
    request: RunRequest,
    request_id: String,
    stream: bool,
    on_event: Channel<StreamEvent>,
) -> Result<RunOutcome, String> {
    let core = state.core.clone();
    let cancellations = state.cancellations.clone();
    run_request(
        core,
        cancellations,
        request,
        request_id,
        stream,
        on_event,
        RunExtras::default(),
    )
    .await
}

async fn run_request(
    core: Arc<CoreApp>,
    cancellations: Arc<Mutex<HashMap<String, CancellationToken>>>,
    request: RunRequest,
    request_id: String,
    stream: bool,
    on_event: Channel<StreamEvent>,
    extras: RunExtras,
) -> Result<RunOutcome, String> {
    let cancel = CancellationToken::new();
    if let Ok(mut map) = cancellations.lock() {
        map.insert(request_id.clone(), cancel.clone());
    }

    let outcome = if stream {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
        let task_core = core.clone();
        let task_request = request.clone();
        let task_cancel = cancel.clone();
        let task_extras = extras.clone();
        let task = tauri::async_runtime::spawn(async move {
            task_core
                .stream_action(&task_request, tx, &task_cancel, &task_extras)
                .await
        });

        while let Some(chunk) = rx.recv().await {
            if on_event.send(StreamEvent::Chunk { text: chunk }).is_err() {
                cancel.cancel();
                break;
            }
        }

        match task.await {
            Ok(result) => result,
            Err(err) => Err(shortcut_core::Error::msg(format!("task failed: {err}"))),
        }
    } else {
        core.complete_action(&request, &cancel, &extras).await
    };

    if let Ok(mut map) = cancellations.lock() {
        map.remove(&request_id);
    }

    match outcome {
        Ok(done) => {
            let _ = on_event.send(StreamEvent::Done {
                text: done.text.clone(),
                provider: done.provider.clone(),
                model: done.model.clone(),
                usage: done.usage.clone(),
            });
            Ok(done)
        }
        Err(err) => {
            if cancel.is_cancelled() {
                return Err("cancelled".to_string());
            }
            let message = err.to_string();
            let _ = on_event.send(StreamEvent::Error {
                message: message.clone(),
            });
            Err(message)
        }
    }
}

// --- Follow-up --------------------------------------------------------------

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn run_follow_up(
    state: State<'_, AppState>,
    request: RunRequest,
    initial_answer: String,
    turns: Vec<FollowUpTurn>,
    user_prompt: String,
    request_id: String,
    stream: bool,
    on_event: Channel<StreamEvent>,
) -> Result<RunOutcome, String> {
    let core = state.core.clone();
    let cancellations = state.cancellations.clone();
    run_follow_up_request(
        core,
        cancellations,
        request,
        initial_answer,
        turns,
        user_prompt,
        request_id,
        stream,
        on_event,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_follow_up_request(
    core: Arc<CoreApp>,
    cancellations: Arc<Mutex<HashMap<String, CancellationToken>>>,
    request: RunRequest,
    initial_answer: String,
    turns: Vec<FollowUpTurn>,
    user_prompt: String,
    request_id: String,
    stream: bool,
    on_event: Channel<StreamEvent>,
) -> Result<RunOutcome, String> {
    let cancel = CancellationToken::new();
    if let Ok(mut map) = cancellations.lock() {
        map.insert(request_id.clone(), cancel.clone());
    }

    let extras = RunExtras::default();
    let outcome = if stream {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
        let task_core = core.clone();
        let task_request = request.clone();
        let task_initial = initial_answer.clone();
        let task_turns = turns.clone();
        let task_prompt = user_prompt.clone();
        let task_cancel = cancel.clone();
        let task_extras = extras.clone();
        let task = tauri::async_runtime::spawn(async move {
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
            if on_event.send(StreamEvent::Chunk { text: chunk }).is_err() {
                cancel.cancel();
                break;
            }
        }

        match task.await {
            Ok(result) => result,
            Err(err) => Err(shortcut_core::Error::msg(format!("task failed: {err}"))),
        }
    } else {
        core.complete_follow_up(
            &request,
            &initial_answer,
            &turns,
            &user_prompt,
            &cancel,
            &extras,
        )
        .await
    };

    if let Ok(mut map) = cancellations.lock() {
        map.remove(&request_id);
    }

    match outcome {
        Ok(done) => {
            let _ = on_event.send(StreamEvent::Done {
                text: done.text.clone(),
                provider: done.provider.clone(),
                model: done.model.clone(),
                usage: done.usage.clone(),
            });
            Ok(done)
        }
        Err(err) => {
            if cancel.is_cancelled() {
                return Err("cancelled".to_string());
            }
            let message = err.to_string();
            let _ = on_event.send(StreamEvent::Error {
                message: message.clone(),
            });
            Err(message)
        }
    }
}

// --- Context Capsule --------------------------------------------------------

#[tauri::command]
pub fn retry_screen(app: AppHandle) {
    screen::retry(&app);
}

#[tauri::command]
pub fn get_screen_context(app: AppHandle) -> Option<ScreenView> {
    screen::current_view(&app)
}

#[tauri::command]
pub fn get_screen_actions(app: AppHandle) -> Vec<ScreenActionView> {
    screen::actions(&app)
}

#[tauri::command]
pub async fn copy_screen_text(app: AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || screen::copy_text(&app))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub fn get_screen_notice(app: AppHandle) -> Option<serde_json::Value> {
    screen::current_notice(&app)
}

#[tauri::command]
pub fn get_screen_action_payload(state: State<'_, AppState>) -> Option<ScreenActionPayload> {
    state
        .screen_action
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
}

#[tauri::command]
pub async fn execute_screen_action(
    app: AppHandle,
    session_id: String,
    action_id: String,
    user_prompt: Option<String>,
    target_lang: Option<String>,
    include_image: bool,
) -> Result<(), String> {
    screen::execute(
        &app,
        &session_id,
        &action_id,
        user_prompt,
        target_lang,
        include_image,
    )
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn run_screen_action(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    action_id: String,
    user_prompt: Option<String>,
    target_lang: Option<String>,
    include_image: bool,
    request_id: String,
    stream: bool,
    on_event: Channel<StreamEvent>,
) -> Result<RunOutcome, String> {
    let core = state.core.clone();
    let cancellations = state.cancellations.clone();
    let plan = screen::prepare_run(
        &app,
        &session_id,
        &action_id,
        user_prompt,
        target_lang,
        include_image,
    )?;
    let mut request = plan.request;

    if plan.include_image {
        let Some(image) = plan.image.clone() else {
            return Err("Gambar layar tidak tersedia".to_string());
        };
        let jpeg = tauri::async_runtime::spawn_blocking(move || {
            shortcut_context::capture::encode_jpeg(&image, 1280, 80)
        })
        .await
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "Gagal mengompres gambar layar".to_string())?;
        request.image_base64 = Some(base64::engine::general_purpose::STANDARD.encode(jpeg));
    }

    let extras = RunExtras {
        thumb_jpeg: plan.thumb,
    };
    run_request(
        core,
        cancellations,
        request,
        request_id,
        stream,
        on_event,
        extras,
    )
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn run_screen_follow_up(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    action_id: String,
    original_user_prompt: Option<String>,
    target_lang: Option<String>,
    initial_answer: String,
    turns: Vec<FollowUpTurn>,
    user_prompt: String,
    provider: Option<String>,
    model: Option<String>,
    request_id: String,
    stream: bool,
    on_event: Channel<StreamEvent>,
) -> Result<RunOutcome, String> {
    let mut plan = screen::prepare_run(
        &app,
        &session_id,
        &action_id,
        original_user_prompt,
        target_lang,
        false,
    )?;
    plan.request.provider = provider;
    plan.request.model = model;
    let core = state.core.clone();
    let cancellations = state.cancellations.clone();
    run_follow_up_request(
        core,
        cancellations,
        plan.request,
        initial_answer,
        turns,
        user_prompt,
        request_id,
        stream,
        on_event,
    )
    .await
}

#[tauri::command]
pub async fn deny_screen_app(app: AppHandle, app_name: String) -> Result<(), String> {
    screen::deny(&app, &app_name)
}

#[tauri::command]
pub fn close_screen(app: AppHandle) {
    screen::close(&app);
}

#[tauri::command]
pub fn cancel_action(state: State<'_, AppState>, request_id: String) {
    if let Ok(map) = state.cancellations.lock() {
        if let Some(token) = map.get(&request_id) {
            token.cancel();
        }
    }
}

// --- Clipboard / shell ------------------------------------------------------

#[tauri::command]
pub async fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.clipboard()
            .write_text(text)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn paste_text(
    app: AppHandle,
    state: State<'_, AppState>,
    text: Option<String>,
) -> Result<bool, String> {
    if let Some(text) = text {
        app.clipboard()
            .write_text(text)
            .map_err(|err| err.to_string())?;
    }
    let target = state.target_window.load(Ordering::SeqCst);
    tauri::async_runtime::spawn_blocking(move || platform::paste_to_window(target))
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn save_text_file(
    app: AppHandle,
    default_name: String,
    content: String,
) -> Result<Option<String>, String> {
    let path = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_file_name(default_name)
            .add_filter("Markdown", &["md"])
            .add_filter("Text", &["txt"])
            .add_filter("All files", &["*"])
            .blocking_save_file()
    })
    .await
    .map_err(|err| err.to_string())?;

    let Some(file_path) = path else {
        return Ok(None);
    };
    let path = file_path.into_path().map_err(|err| err.to_string())?;
    std::fs::write(&path, content).map_err(|err| err.to_string())?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub fn open_external(url: String) -> bool {
    platform::open_external(&url)
}

// --- Window controls --------------------------------------------------------

#[tauri::command]
pub fn close_window(window: WebviewWindow) {
    let _ = window.close();
}

#[tauri::command]
pub fn minimize_window(window: WebviewWindow) {
    let _ = window.minimize();
}

#[tauri::command]
pub fn toggle_pin(window: WebviewWindow) {
    let pinned = !window.is_always_on_top().unwrap_or(false);
    let _ = window.set_always_on_top(pinned);
    let _ = window.emit("pin-state", pinned);
}

#[tauri::command]
pub async fn open_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    section: Option<String>,
) -> Result<(), String> {
    if let Some(section) = section.as_deref() {
        if let Ok(mut slot) = state.settings_section.lock() {
            *slot = Some(section.to_string());
        }
    }
    windows::show_settings(&app);
    if let Some(section) = section {
        let _ = app.emit_to(windows::SETTINGS, "settings-section", section);
    }
    Ok(())
}

#[tauri::command]
pub fn get_settings_section(state: State<'_, AppState>) -> Option<String> {
    state
        .settings_section
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
}

#[tauri::command]
pub fn open_data_dir(state: State<'_, AppState>) -> bool {
    crate::platform::open_folder(&state.core.paths.data_dir)
}

#[tauri::command]
pub fn clear_screen_thumbs(state: State<'_, AppState>) -> Result<usize, String> {
    state
        .core
        .history
        .clear_thumbs()
        .map_err(|err| err.to_string())
}

// --- History ----------------------------------------------------------------

#[tauri::command]
pub async fn get_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<HistoryItem>, String> {
    let core = state.core.clone();
    let limit = limit.unwrap_or(50).clamp(1, 200);
    let offset = offset.unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || {
        core.history_list(limit, offset)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn search_history(
    state: State<'_, AppState>,
    q: String,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<HistoryItem>, String> {
    let core = state.core.clone();
    let limit = limit.unwrap_or(50).clamp(1, 200);
    let offset = offset.unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || {
        core.history_search(&q, limit, offset)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn get_history_item(
    state: State<'_, AppState>,
    id: i64,
) -> Result<Option<HistoryDetail>, String> {
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        core.history_get(id).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn delete_history_item(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        core.history_delete(id).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn clear_history(state: State<'_, AppState>) -> Result<usize, String> {
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        core.history_clear().map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn export_history(state: State<'_, AppState>, ids: Vec<i64>) -> Result<String, String> {
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        core.export_markdown(&ids).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}
