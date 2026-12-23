//! Shortcut AI - Tauri application shell.

mod clipboard;
mod commands;
mod logging;
mod platform;
mod screen;
mod state;
mod tray;
mod update;
mod windows;

use std::str::FromStr;
use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use state::AppState;

fn normalize_hotkey(hotkey: &str) -> String {
    hotkey.replace("CommandOrControl", "CmdOrCtrl")
}

fn shortcut_matches(shortcut: &Shortcut, setting: &str) -> bool {
    Shortcut::from_str(&normalize_hotkey(setting))
        .map(|parsed| parsed == *shortcut)
        .unwrap_or(false)
}

/// Register the clipboard and screen hotkeys. Returns false when at least one
/// registration failed (usually because another app owns the combination).
pub fn register_hotkeys(
    app: &AppHandle,
    clipboard_hotkey: &str,
    screen_hotkey: &str,
    screen_enabled: bool,
) -> bool {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    let clipboard = normalize_hotkey(clipboard_hotkey);
    let mut ok = match manager.register(clipboard.as_str()) {
        Ok(()) => {
            tracing::info!(hotkey = %clipboard, "clipboard hotkey registered");
            true
        }
        Err(err) => {
            tracing::error!(hotkey = %clipboard, error = %err, "clipboard hotkey registration failed");
            false
        }
    };

    if screen_enabled {
        let screen = normalize_hotkey(screen_hotkey);
        if screen != clipboard {
            match manager.register(screen.as_str()) {
                Ok(()) => tracing::info!(hotkey = %screen, "screen hotkey registered"),
                Err(err) => {
                    tracing::error!(hotkey = %screen, error = %err, "screen hotkey registration failed");
                    ok = false;
                }
            }
        }
    }

    if ok {
        tray::update_tooltip(app, clipboard_hotkey, screen_hotkey, screen_enabled);
    }

    ok
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        if state.core.config.settings().clear_history_on_exit {
            let _ = state.core.history.clear_all();
        }
    }
    app.exit(0);
}

pub fn run() {
    let started = std::time::Instant::now();
    let paths = shortcut_core::paths::AppPaths::resolve().expect("data directory");
    logging::init(&paths);
    let first_run = !paths.config().exists();

    let core = Arc::new(shortcut_core::App::init(paths).expect("core initialisation"));
    if first_run {
        // Materialise config.json so "first run" is a one-time state.
        let _ = core.config.save();
    }
    let setup_core = core.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            windows::show_settings(app);
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let state = app.state::<AppState>();
                        let settings = state.core.config.settings();
                        if settings.screen_enabled
                            && shortcut_matches(shortcut, &settings.screen_hotkey)
                        {
                            screen::open(app);
                        } else if shortcut_matches(shortcut, &settings.hotkey) {
                            windows::toggle_popup(app);
                        }
                    }
                })
                .build(),
        )
        .manage(AppState::new(core))
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::update_settings,
            commands::get_auto_paste,
            commands::get_prompts,
            commands::create_prompt,
            commands::update_prompt,
            commands::delete_prompt,
            commands::detect_content,
            commands::get_providers,
            commands::get_clipboard_payload,
            commands::get_action_payload,
            commands::execute_action,
            commands::run_action,
            commands::run_follow_up,
            commands::cancel_action,
            commands::retry_screen,
            commands::get_screen_context,
            commands::get_screen_actions,
            commands::copy_screen_text,
            commands::get_screen_notice,
            commands::get_screen_action_payload,
            commands::execute_screen_action,
            commands::run_screen_action,
            commands::run_screen_follow_up,
            commands::deny_screen_app,
            commands::close_screen,
            commands::copy_text,
            commands::paste_text,
            commands::save_text_file,
            commands::open_external,
            commands::close_window,
            commands::minimize_window,
            commands::toggle_pin,
            commands::open_settings,
            commands::get_settings_section,
            commands::open_data_dir,
            commands::clear_screen_thumbs,
            update::check_and_install_update,
            commands::get_history,
            commands::search_history,
            commands::get_history_item,
            commands::delete_history_item,
            commands::clear_history,
            commands::export_history,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "Shortcut AI starting");

            windows::create_popup(&handle)?;
            tray::create(&handle)?;

            let settings = setup_core.config.settings();
            if !register_hotkeys(
                &handle,
                &settings.hotkey,
                &settings.screen_hotkey,
                settings.screen_enabled,
            ) {
                let fallback_clipboard = "CommandOrControl+Shift+Q";
                let fallback_screen = "CommandOrControl+Shift+S";
                if register_hotkeys(
                    &handle,
                    fallback_clipboard,
                    fallback_screen,
                    settings.screen_enabled,
                ) {
                    tracing::warn!("configured hotkeys unavailable; using defaults");
                    let _ = setup_core.update_settings(serde_json::json!({
                        "hotkey": fallback_clipboard,
                        "screen_hotkey": fallback_screen,
                    }));
                } else {
                    tracing::error!("default hotkeys could not be registered");
                }
            }

            if first_run {
                windows::show_settings(&handle);
            }

            // Expired screen thumbnails are deleted hourly (and on startup).
            let cleanup_core = setup_core.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                    if let Ok(count) = cleanup_core.history.cleanup_thumbs() {
                        if count > 0 {
                            tracing::info!(count, "expired screen thumbnails removed");
                        }
                    }
                    if let Ok(count) = cleanup_core.cleanup_history() {
                        if count > 0 {
                            tracing::info!(count, "old history rows removed");
                        }
                    }
                }
            });

            tracing::info!(
                elapsed_ms = started.elapsed().as_millis() as u64,
                "startup complete"
            );

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == windows::POPUP {
                if let tauri::WindowEvent::Focused(false) = event {
                    windows::schedule_popup_hide(window.app_handle().clone());
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Shortcut AI");
}
