//! Window lifecycle: pre-created popup/result windows, geometry and hiding.

use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::clipboard;
use crate::platform;
use crate::state::{ActionPayload, AppState, ScreenActionPayload, ScreenLoading};

pub const POPUP: &str = "popup";
pub const RESULT: &str = "result";
pub const SETTINGS: &str = "settings";
pub const SCREEN: &str = "screen";

pub fn create_popup(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, POPUP, WebviewUrl::App("pages/popup.html".into()))
        .title("Shortcut AI")
        .inner_size(320.0, 420.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build()
}

pub fn create_result(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, RESULT, WebviewUrl::App("pages/result.html".into()))
        .title("Shortcut AI — Hasil")
        .inner_size(520.0, 450.0)
        .min_inner_size(340.0, 220.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .visible(false)
        .build()
}

pub fn create_screen(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window =
        WebviewWindowBuilder::new(app, SCREEN, WebviewUrl::App("pages/screen.html".into()))
            .title("Shortcut AI — Layar")
            .inner_size(360.0, 600.0)
            .min_inner_size(320.0, 480.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(true)
            .visible(false)
            .build()?;

    // The capsule must never appear in the screenshot it is analysing.
    if let Ok(hwnd) = window.hwnd() {
        platform::exclude_from_capture(hwnd.0 as isize);
    }
    Ok(window)
}

pub fn ensure_popup(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(POPUP)
        .or_else(|| create_popup(app).ok())
}

pub fn ensure_result(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(RESULT)
        .or_else(|| create_result(app).ok())
}

pub fn ensure_screen(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(window) = app.get_webview_window(SCREEN) {
        return Some(window);
    }
    match create_screen(app) {
        Ok(window) => Some(window),
        Err(err) => {
            tracing::error!(?err, "failed to create screen window");
            None
        }
    }
}

pub fn toggle_popup(app: &AppHandle) {
    let Some(window) = ensure_popup(app) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        return;
    }
    show_popup(app);
}

pub fn show_popup(app: &AppHandle) {
    let Some(window) = ensure_popup(app) else {
        return;
    };

    // Capture the target before our window steals focus.
    let state = app.state::<AppState>();
    state
        .target_window
        .store(platform::foreground_window(), Ordering::SeqCst);

    // Reading and encoding clipboard images can take hundreds of ms; keep it
    // off the main thread so the popup appears immediately. Clear the previous
    // payload and track a generation so an older capture cannot overwrite it.
    let generation = state.clipboard_generation.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut slot) = state.clipboard_payload.lock() {
        *slot = None;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let payload = clipboard::capture(&handle);
        let state = handle.state::<AppState>();
        if state.clipboard_generation.load(Ordering::SeqCst) != generation {
            return;
        }
        if let Ok(mut slot) = state.clipboard_payload.lock() {
            *slot = Some(payload.clone());
        }
        if let Some(window) = handle.get_webview_window(POPUP) {
            let _ = window.emit("clipboard-data", payload);
        }
    });

    position_near_cursor(&window, 12);
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn hide_popup(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(POPUP) {
        let _ = window.hide();
    }
}

pub fn hide_screen(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SCREEN) {
        let _ = window.hide();
    }
}

pub fn show_screen_capsule(app: &AppHandle, loading: Option<ScreenLoading>) {
    let Some(window) = ensure_screen(app) else {
        return;
    };
    hide_popup(app);
    position_near_cursor(&window, 14);
    let _ = window.show();
    let _ = window.set_focus();
    if let Some(loading) = loading {
        let _ = window.emit("screen-loading", loading);
    }
}

pub fn show_screen_result(app: &AppHandle, payload: ScreenActionPayload) {
    let window = ensure_result(app);
    hide_screen(app);
    hide_popup(app);

    let Some(window) = window else {
        return;
    };
    if let Ok(mut slot) = app.state::<AppState>().screen_action.lock() {
        *slot = Some(payload.clone());
    }
    if let Ok(mut slot) = app.state::<AppState>().action_payload.lock() {
        *slot = None;
    }

    position_near_cursor(&window, 18);
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit("screen-action", payload);
}

pub fn show_result(app: &AppHandle, payload: ActionPayload) {
    // Build (or reuse) the result window before hiding the popup, so the
    // transition has no empty-desktop gap. First creation costs ~300 ms, which
    // is negligible next to the model's own latency.
    let window = ensure_result(app);
    hide_screen(app);
    hide_popup(app);

    if let Ok(mut slot) = app.state::<AppState>().screen_action.lock() {
        *slot = None;
    }

    let Some(window) = window else {
        return;
    };

    if let Ok(mut slot) = app.state::<AppState>().action_payload.lock() {
        *slot = Some(payload.clone());
    }

    position_near_cursor(&window, 18);
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit("action-request", payload);
}

pub fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS) {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }

    let window =
        WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("pages/settings.html".into()))
            .title("Shortcut AI — Pengaturan")
            .inner_size(900.0, 650.0)
            .min_inner_size(760.0, 520.0)
            .decorations(false)
            .resizable(true)
            .visible(false)
            .build();

    if let Ok(window) = window {
        let _ = window.center();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Hide the popup shortly after it loses focus, unless the cursor is over it or
/// the result window is in use. Re-arms itself while the cursor hovers.
pub fn schedule_popup_hide(app: AppHandle) {
    let state = app.state::<AppState>();
    let generation = state.popup_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let slot = state.popup_generation.clone();

    tauri::async_runtime::spawn(async move {
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if slot.load(Ordering::SeqCst) != generation {
                return;
            }

            let Some(window) = app.get_webview_window(POPUP) else {
                return;
            };
            if !window.is_visible().unwrap_or(false) {
                return;
            }
            if window.is_focused().unwrap_or(false) {
                return;
            }
            if let Some(result) = app.get_webview_window(RESULT) {
                if result.is_focused().unwrap_or(false) {
                    return;
                }
            }
            if cursor_inside(&window) {
                continue;
            }
            let _ = window.hide();
            return;
        }
    });
}

fn position_near_cursor(window: &WebviewWindow, offset_y: i32) {
    let (cursor_x, cursor_y) = platform::cursor_position();
    let (left, top, right, bottom) = platform::work_area_at(cursor_x, cursor_y);
    let size = window.outer_size().unwrap_or(PhysicalSize::new(320, 420));

    let mut x = cursor_x - 12;
    let mut y = cursor_y + offset_y;

    if x + size.width as i32 > right - 8 {
        x = right - size.width as i32 - 8;
    }
    if y + size.height as i32 > bottom - 8 {
        y = cursor_y - size.height as i32 - offset_y;
    }
    x = x.max(left + 8);
    y = y.max(top + 8);

    let _ = window.set_position(PhysicalPosition::new(x, y));
}

fn cursor_inside(window: &WebviewWindow) -> bool {
    let Ok(position) = window.outer_position() else {
        return false;
    };
    let Ok(size) = window.outer_size() else {
        return false;
    };
    let (cursor_x, cursor_y) = platform::cursor_position();
    cursor_x >= position.x
        && cursor_x <= position.x + size.width as i32
        && cursor_y >= position.y
        && cursor_y <= position.y + size.height as i32
}
