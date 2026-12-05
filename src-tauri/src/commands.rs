//! Tauri commands — the only surface the renderer can call.

use std::sync::atomic::Ordering;

use rightclick_core::actions::{DetectResult, RunOutcome, RunRequest};
use rightclick_core::config::CustomPrompt;
use rightclick_core::history::{HistoryDetail, HistoryItem};
use rightclick_core::provider::ProviderStatus;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tokio_util::sync::CancellationToken;

use crate::state::{ActionPayload, AppState, ClipboardPayload};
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
    let before = state.core.config.settings().hotkey;
    let view = state
        .core
        .update_settings(patch)
        .map_err(|err| err.to_string())?;
    let after = state.core.config.settings().hotkey;

    if before != after && !crate::register_hotkey(&app, &after) {
        let _ = crate::register_hotkey(&app, &before);
        let _ = state.core.update_settings(json!({ "hotkey": before }));
        return Err(format!(
            "Hotkey '{after}' tidak bisa didaftarkan (mungkin dipakai aplikasi lain)"
        ));
    }

    let _ = app.emit("settings-changed", ());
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
pub async fn toggle_popup(app: AppHandle) {
    windows::toggle_popup(&app);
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
    let cancel = CancellationToken::new();
    if let Ok(mut map) = cancellations.lock() {
        map.insert(request_id.clone(), cancel.clone());
    }

    let outcome = if stream {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
        let task_core = core.clone();
        let task_request = request.clone();
        let task_cancel = cancel.clone();
        let task = tauri::async_runtime::spawn(async move {
            task_core
                .stream_action(&task_request, tx, &task_cancel)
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
            Err(err) => Err(rightclick_core::Error::msg(format!("task failed: {err}"))),
        }
    } else {
        core.complete_action(&request, &cancel).await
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
pub fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard()
        .write_text(text)
        .map_err(|err| err.to_string())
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
pub async fn open_settings(app: AppHandle) {
    windows::show_settings(&app);
}

#[tauri::command]
pub async fn update_hotkey(app: AppHandle, hotkey: String) -> bool {
    crate::register_hotkey(&app, &hotkey)
}

// --- History ----------------------------------------------------------------

#[tauri::command]
pub fn get_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<HistoryItem>, String> {
    let limit = limit.unwrap_or(50).clamp(1, 200);
    state
        .core
        .history_list(limit, offset.unwrap_or(0))
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn search_history(
    state: State<'_, AppState>,
    q: String,
    limit: Option<usize>,
) -> Result<Vec<HistoryItem>, String> {
    state
        .core
        .history_search(&q, limit.unwrap_or(50).clamp(1, 200))
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_history_item(
    state: State<'_, AppState>,
    id: i64,
) -> Result<Option<HistoryDetail>, String> {
    state.core.history_get(id).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn delete_history_item(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    state.core.history_delete(id).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<usize, String> {
    state.core.history_clear().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn export_history(state: State<'_, AppState>, ids: Vec<i64>) -> Result<String, String> {
    state
        .core
        .export_markdown(&ids)
        .map_err(|err| err.to_string())
}
