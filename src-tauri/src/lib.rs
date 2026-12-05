//! shortcutAI — Tauri application shell.

mod clipboard;
mod commands;
mod logging;
mod platform;
mod state;
mod tray;
mod windows;

use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use state::AppState;

/// Normalize the Electron-style hotkey for the global-shortcut plugin.
pub fn register_hotkey(app: &AppHandle, hotkey: &str) -> bool {
    let normalized = hotkey.replace("CommandOrControl", "CmdOrCtrl");
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    match manager.register(normalized.as_str()) {
        Ok(()) => {
            tracing::info!(hotkey = %normalized, "global hotkey registered");
            true
        }
        Err(err) => {
            tracing::error!(hotkey = %normalized, error = %err, "global hotkey registration failed");
            false
        }
    }
}

pub fn run() {
    let started = std::time::Instant::now();
    let paths = rightclick_core::paths::AppPaths::resolve().expect("data directory");
    logging::init(&paths);
    let first_run = !paths.config().exists();

    let core = Arc::new(rightclick_core::App::init(paths).expect("core initialisation"));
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
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        windows::toggle_popup(app);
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
            commands::toggle_popup,
            commands::run_action,
            commands::cancel_action,
            commands::copy_text,
            commands::paste_text,
            commands::save_text_file,
            commands::open_external,
            commands::close_window,
            commands::minimize_window,
            commands::toggle_pin,
            commands::open_settings,
            commands::update_hotkey,
            commands::get_history,
            commands::search_history,
            commands::get_history_item,
            commands::delete_history_item,
            commands::clear_history,
            commands::export_history,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "shortcutAI starting");

            windows::create_popup(&handle)?;
            tray::create(&handle)?;

            let hotkey = setup_core.config.settings().hotkey;
            if !register_hotkey(&handle, &hotkey) {
                register_hotkey(&handle, "CmdOrCtrl+Shift+Q");
            }

            if first_run {
                windows::show_settings(&handle);
            }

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
        .expect("error while running shortcutAI");
}
