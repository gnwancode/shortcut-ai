//! Context Capsule orchestration: capture, view state, actions.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use shortcut_context::capture::CapturedImage;
use shortcut_context::{foreground, CaptureOptions, ContextError, ScreenContext as Captured};
use shortcut_core::actions::{RunRequest, ScreenContext as CoreScreenContext};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::platform;
use crate::state::{
    AppState, ScreenActionPayload, ScreenActionView, ScreenLoading, ScreenSession, ScreenView,
};
use crate::windows;

pub fn open(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.core.config.settings();
    if !settings.screen_enabled {
        return;
    }

    let hwnd = platform::foreground_window();
    tracing::info!(hwnd, "screen context requested");
    let Some(info) = foreground::window_info(hwnd) else {
        tracing::warn!(hwnd, "no window info for foreground window");
        let notice = json!({
            "kind": "error",
            "message": "Tidak ada jendela aktif yang bisa dibaca"
        });
        remember(app, &notice);
        windows::show_screen_capsule(app, None);
        let _ = app.emit_to(windows::SCREEN, "screen-error", notice);
        return;
    };
    tracing::info!(pid = info.pid, app = %info.app, "screen target captured");
    if info.pid == std::process::id() {
        // The capsule has focus: pressing the hotkey again closes it instead
        // of trying to read ourselves.
        tracing::info!("foreground window belongs to Shortcut AI; toggling capsule");
        let capsule_visible = app
            .get_webview_window(windows::SCREEN)
            .and_then(|window| window.is_visible().ok())
            .unwrap_or(false);
        if capsule_visible {
            windows::hide_screen(app);
            return;
        }

        // The popup, result or settings window has focus. Read the window the
        // clipboard action came from, if we still know it.
        let fallback = state.target_window.load(Ordering::SeqCst);
        if fallback != 0 && fallback != hwnd {
            if let Some(target) = foreground::window_info(fallback) {
                if target.pid != std::process::id() {
                    tracing::info!(app = %target.app, "screen target from previous window");
                    start(app, fallback, target, settings);
                    return;
                }
            }
        }
        return;
    }

    start(app, hwnd, info, settings);
}

/// Re-read the window that was captured before, without relying on the
/// capsule's own focus. Used by the capsule's Retry button.
pub fn retry(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.core.config.settings();
    if !settings.screen_enabled {
        return;
    }
    let hwnd = state.screen_target.load(Ordering::Relaxed);
    if hwnd == 0 {
        let notice = json!({
            "kind": "error",
            "message": "Tidak ada jendela target untuk dicoba ulang"
        });
        remember(app, &notice);
        let _ = app.emit_to(windows::SCREEN, "screen-error", notice);
        return;
    }
    match foreground::window_info(hwnd) {
        Some(info) if info.pid != std::process::id() => start(app, hwnd, info, settings),
        _ => {
            let notice = json!({
                "kind": "error",
                "message": "Jendela target sudah tidak tersedia"
            });
            remember(app, &notice);
            let _ = app.emit_to(windows::SCREEN, "screen-error", notice);
        }
    }
}

fn remember(app: &AppHandle, notice: &serde_json::Value) {
    if let Ok(mut slot) = app.state::<AppState>().screen_notice.lock() {
        *slot = Some(notice.clone());
    }
}

fn forget(app: &AppHandle) {
    if let Ok(mut slot) = app.state::<AppState>().screen_notice.lock() {
        *slot = None;
    }
}

pub fn current_notice(app: &AppHandle) -> Option<serde_json::Value> {
    app.state::<AppState>()
        .screen_notice
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
}

/// Read UI Automation while the target still owns focus (browsers only expose
/// page text then), then hand the tree to the capture worker.
fn start(
    app: &AppHandle,
    hwnd: isize,
    info: shortcut_context::WindowInfo,
    settings: shortcut_core::config::Settings,
) {
    forget(app);
    let generation = {
        let state = app.state::<AppState>();
        // The previous context is no longer valid while a new capture runs.
        if let Ok(mut slot) = state.screen.lock() {
            *slot = None;
        }
        state.screen_generation.fetch_add(1, Ordering::SeqCst) + 1
    };
    if shortcut_context::privacy::is_denied(&info.app, &settings.screen_denylist) {
        app.state::<AppState>()
            .screen_target
            .store(hwnd, Ordering::Relaxed);
        let notice = json!({"kind": "denied", "app": info.app, "app_name": info.app_name});
        remember(app, &notice);
        windows::show_screen_capsule(app, None);
        let _ = app.emit_to(windows::SCREEN, "screen-denied", notice);
        return;
    }

    let worker = app.clone();
    std::thread::spawn(move || {
        let was_foreground = platform::foreground_window() == hwnd;
        platform::focus_window(hwnd);
        if !was_foreground {
            // Give the target a moment to become foreground owner before UIA
            // queries it (browsers enable their accessibility tree lazily).
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        let started = std::time::Instant::now();
        let mut uia = extract_with_timeout(hwnd, info.pid, 300, 900);
        if is_browser(&info.app) && !uia.document_found {
            // The first UIA query wakes Chromium's accessibility tree; a second
            // one reads the page instead of only the toolbar.
            std::thread::sleep(std::time::Duration::from_millis(120));
            let retry = extract_with_timeout(hwnd, info.pid, 300, 900);
            if retry.document_found {
                uia = retry;
            }
        }
        let uia_ms = started.elapsed().as_millis() as u64;
        let handle = worker.clone();
        let _ = worker.run_on_main_thread(move || {
            begin(&handle, hwnd, info, settings, uia, uia_ms, generation);
        });
    });
}

const MAX_PENDING_UIA_THREADS: usize = 4;
static PENDING_UIA_THREADS: AtomicUsize = AtomicUsize::new(0);

struct PendingUiaGuard;

impl Drop for PendingUiaGuard {
    fn drop(&mut self) {
        PENDING_UIA_THREADS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// UI Automation COM calls can block indefinitely on some WinUI/UWP windows.
/// Run the extraction on a disposable thread and fall back to OCR after a short
/// wait so the capsule never hangs on a hostile accessibility tree. Pending
/// threads are capped: a hung COM call keeps its slot until the OS returns.
fn extract_with_timeout(
    hwnd: isize,
    pid: u32,
    budget_ms: u64,
    wait_ms: u64,
) -> shortcut_context::uia::UiaResult {
    let mut active = PENDING_UIA_THREADS.load(Ordering::SeqCst);
    loop {
        if active >= MAX_PENDING_UIA_THREADS {
            tracing::warn!(
                limit = MAX_PENDING_UIA_THREADS,
                "too many pending UIA extractions; falling back to OCR"
            );
            return shortcut_context::uia::UiaResult::default();
        }
        match PENDING_UIA_THREADS.compare_exchange(
            active,
            active + 1,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => break,
            Err(current) => active = current,
        }
    }

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _guard = PendingUiaGuard;
        let result = shortcut_context::uia::extract(hwnd, pid, budget_ms);
        let _ = tx.send(result);
    });
    match rx.recv_timeout(std::time::Duration::from_millis(wait_ms)) {
        Ok(result) => result,
        Err(_) => {
            tracing::warn!(hwnd, wait_ms, "UIA timed out; falling back to OCR");
            shortcut_context::uia::UiaResult::default()
        }
    }
}

fn is_browser(app: &str) -> bool {
    matches!(
        app.to_ascii_lowercase().as_str(),
        "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "arc.exe"
            | "vivaldi.exe"
    )
}

fn begin(
    app: &AppHandle,
    hwnd: isize,
    info: shortcut_context::WindowInfo,
    settings: shortcut_core::config::Settings,
    uia: shortcut_context::uia::UiaResult,
    uia_ms: u64,
    generation: u64,
) {
    let state = app.state::<AppState>();
    if state.screen_generation.load(Ordering::SeqCst) != generation {
        return;
    }
    state.screen_target.store(hwnd, Ordering::Relaxed);
    // Auto-paste for a screen result must target the app that was read.
    state.target_window.store(hwnd, Ordering::SeqCst);

    // Take the pixels while the capsule is hidden: its always-on-top window
    // would otherwise appear in the image (or as a black box when excluded).
    windows::hide_screen(app);
    windows::hide_popup(app);
    let capture_started = std::time::Instant::now();
    let image = shortcut_context::capture::capture_window(
        hwnd,
        (info.left, info.top, info.right, info.bottom),
    );
    let capture_ms = capture_started.elapsed().as_millis() as u64;

    let loading = ScreenLoading {
        app: info.app.clone(),
        app_name: info.app_name.clone(),
        title: info.title.clone(),
    };
    windows::show_screen_capsule(app, Some(loading));

    let options = CaptureOptions {
        include_image: true,
        ocr: true,
        force_ocr: false,
        redact: settings.redact_sensitive,
        denylist: settings.screen_denylist.clone(),
        uia_budget_ms: 300,
    };

    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let outcome = shortcut_context::context::capture_window_prepared(
            hwnd, &options, uia, uia_ms, image, capture_ms,
        );
        let state = handle.state::<AppState>();
        if state.screen_generation.load(Ordering::SeqCst) != generation {
            return;
        }

        match outcome {
            Ok(capture) => {
                let id = new_session_id();
                let view = ScreenView::from_capture(&id, &capture);
                if let Ok(mut slot) = state.screen.lock() {
                    *slot = Some(ScreenSession {
                        id,
                        context: capture.context,
                        image: capture.image.map(Arc::new),
                        thumb_jpeg: capture.thumb_jpeg.map(Arc::new),
                    });
                }
                let _ = handle.emit_to(windows::SCREEN, "screen-context", view);
            }
            Err(ContextError::Denied(app_name)) => {
                let notice = json!({"kind": "denied", "app": info.app, "app_name": app_name});
                remember(&handle, &notice);
                let _ = handle.emit_to(windows::SCREEN, "screen-denied", notice);
            }
            Err(error) => {
                let notice = json!({"kind": "error", "message": error.to_string()});
                remember(&handle, &notice);
                let _ = handle.emit_to(windows::SCREEN, "screen-error", notice);
            }
        }
    });
}

pub fn current_view(app: &AppHandle) -> Option<ScreenView> {
    let state = app.state::<AppState>();
    let slot = state.screen.lock().ok()?;
    slot.as_ref().map(ScreenView::from_session)
}

pub fn actions(app: &AppHandle) -> Vec<ScreenActionView> {
    let state = app.state::<AppState>();
    state
        .core
        .screen_actions()
        .into_iter()
        .map(|prompt| ScreenActionView {
            has_target_lang: shortcut_core::prompts::has_target_lang(&prompt),
            id: prompt.id,
            name: prompt.name,
            icon: prompt.icon,
            description: prompt.description,
            needs_vision: prompt.needs_vision,
        })
        .collect()
}

/// Dispatch an action to the streaming result window.
pub fn execute(
    app: &AppHandle,
    session_id: &str,
    action_id: &str,
    user_prompt: Option<String>,
    target_lang: Option<String>,
    include_image: bool,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let prompt = state
        .core
        .prompts()
        .into_iter()
        .find(|prompt| prompt.id == action_id)
        .ok_or_else(|| format!("Aksi tidak dikenal: {action_id}"))?;

    let (view, has_image) = {
        let slot = state
            .screen
            .lock()
            .map_err(|_| "state layar tidak tersedia".to_string())?;
        let session = slot
            .as_ref()
            .ok_or_else(|| "Konteks layar tidak tersedia".to_string())?;
        if session.id != session_id {
            return Err("Konteks layar sudah kedaluwarsa, buka ulang dengan hotkey".to_string());
        }
        (ScreenView::from_session(session), session.image.is_some())
    };

    if prompt.needs_vision && !has_image {
        return Err("Aksi ini membutuhkan gambar, tetapi screenshot tidak tersedia".to_string());
    }

    let payload = ScreenActionPayload {
        screen: true,
        session_id: session_id.to_string(),
        action_id: action_id.to_string(),
        action_name: prompt.name,
        action_icon: prompt.icon,
        user_prompt,
        target_lang,
        include_image: include_image || prompt.needs_vision,
        app_label: format!("{} · {}", view.app_name, view.title),
    };
    windows::show_screen_result(app, payload);
    Ok(())
}

pub struct ScreenRunPlan {
    pub request: RunRequest,
    pub image: Option<Arc<CapturedImage>>,
    pub include_image: bool,
    pub thumb: Option<Vec<u8>>,
}

/// Build the core request for a screen action. The full JPEG is encoded by the
/// caller only when `include_image` is true, so text-only actions stay fast.
pub fn prepare_run(
    app: &AppHandle,
    session_id: &str,
    action_id: &str,
    user_prompt: Option<String>,
    target_lang: Option<String>,
    include_image: bool,
) -> Result<ScreenRunPlan, String> {
    let state = app.state::<AppState>();
    let settings = state.core.config.settings();
    let prompt = state
        .core
        .prompts()
        .into_iter()
        .find(|prompt| prompt.id == action_id)
        .ok_or_else(|| format!("Aksi tidak dikenal: {action_id}"))?;

    let (context, image, thumb) = {
        let slot = state
            .screen
            .lock()
            .map_err(|_| "state layar tidak tersedia".to_string())?;
        let session = slot
            .as_ref()
            .ok_or_else(|| "Konteks layar tidak tersedia".to_string())?;
        if session.id != session_id {
            return Err("Konteks layar sudah kedaluwarsa".to_string());
        }
        (
            session.context.clone(),
            session.image.clone(),
            session.thumb_jpeg.clone(),
        )
    };

    let include = include_image || prompt.needs_vision;
    if include && image.is_none() {
        return Err("Gambar layar tidak tersedia".to_string());
    }

    let request = RunRequest {
        action_id: action_id.to_string(),
        content: String::new(),
        image_base64: None,
        image_mime_type: Some("image/jpeg".to_string()),
        target_lang,
        user_prompt,
        provider: None,
        model: None,
        screen: Some(to_core_context(&context)),
    };

    Ok(ScreenRunPlan {
        request,
        image,
        include_image: include,
        thumb: if settings.store_screen_thumb {
            thumb.map(|thumb| (*thumb).clone())
        } else {
            None
        },
    })
}

pub fn close(app: &AppHandle) {
    windows::hide_screen(app);
    forget(app);
    app.state::<AppState>()
        .screen_generation
        .fetch_add(1, Ordering::SeqCst);
    if let Ok(mut slot) = app.state::<AppState>().screen.lock() {
        *slot = None;
    }
}

fn clean_copied_text(value: &str, title: &str) -> String {
    const CHROME: [&str; 18] = [
        "Status Bar",
        "Application",
        "Vertical",
        "Horizontal",
        "System",
        "Minimize",
        "Maximize",
        "Close",
        "File",
        "Edit",
        "Format",
        "View",
        "Help",
        "Line up",
        "Line down",
        "Windows (CRLF)",
        "UTF-8",
        "100%",
    ];
    let mut out = String::new();
    for line in value.lines() {
        let trimmed = line.trim();
        if trimmed == title || CHROME.contains(&trimmed) {
            continue;
        }
        if trimmed.starts_with("Ln ") && trimmed.contains(", Col ") {
            continue;
        }
        if trimmed.ends_with('%')
            && trimmed[..trimmed.len() - 1]
                .chars()
                .all(|ch| ch.is_ascii_digit())
        {
            continue;
        }
        if !trimmed.is_empty() || !out.is_empty() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

/// Copy the already-redacted screen text without calling a model.
pub fn copy_text(app: &AppHandle) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let (fallback, title, image) = {
        let slot = state
            .screen
            .lock()
            .map_err(|_| "Konteks layar tidak tersedia".to_string())?;
        let session = slot
            .as_ref()
            .ok_or_else(|| "Konteks layar tidak tersedia".to_string())?;
        (
            session.context.visible_text.clone(),
            session.context.title.clone(),
            session.image.clone(),
        )
    };

    // UIA gives the document text first, then menus/status chrome. Strip the
    // chrome so "Salin teks" copies content, not the window furniture. OCR is a
    // local fallback when UIA produced almost nothing.
    let mut text = clean_copied_text(&fallback, &title);
    if text.chars().count() < 8 {
        if let Some(ocr) = image.and_then(|image| shortcut_context::ocr::recognize(&image)) {
            text = clean_copied_text(&ocr, &title);
        }
    }
    let (text, _) = shortcut_context::privacy::redact(&text);
    if text.trim().is_empty() {
        return Err("Tidak ada teks yang bisa disalin".to_string());
    }
    app.clipboard()
        .write_text(text.clone())
        .map_err(|err| err.to_string())?;
    Ok(text.chars().count())
}

pub fn deny(app: &AppHandle, app_name: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut settings = state.core.config.settings();
    if !settings
        .screen_denylist
        .iter()
        .any(|value| value.eq_ignore_ascii_case(app_name))
    {
        settings.screen_denylist.push(app_name.to_string());
    }
    state
        .core
        .update_settings(json!({"screen_denylist": settings.screen_denylist}))
        .map_err(|error| error.to_string())?;
    close(app);
    Ok(())
}

fn to_core_context(context: &Captured) -> CoreScreenContext {
    CoreScreenContext {
        app: context.app.clone(),
        app_name: context.app_name.clone(),
        title: context.title.clone(),
        url: context.url.clone(),
        selection: context.selection.clone(),
        visible_text: context.visible_text.clone(),
        text_source: context.text_source.as_str().to_string(),
        redactions: context.redactions,
        width: context.width,
        height: context.height,
    }
}

fn new_session_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{}-{}", std::process::id(), nanos)
}

#[cfg(test)]
mod tests {
    use super::clean_copied_text;

    #[test]
    fn copies_document_without_window_chrome() {
        let text = "*Untitled - Notepad\nRencana rapat\nTim: Andi\nStatus Bar\nLn 4, Col 2\n100%\nWindows (CRLF)\nUTF-8\nFile\nEdit\nHelp";
        assert_eq!(
            clean_copied_text(text, "*Untitled - Notepad"),
            "Rencana rapat\nTim: Andi"
        );
    }
}
