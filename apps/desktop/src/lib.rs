pub mod app;
pub mod capture;
pub mod clipboard;
pub mod events;
pub mod logging;
pub mod markdown;
pub mod platform;
pub mod theme;
pub mod ui_popup;
pub mod ui_result;
pub mod ui_screen;
pub mod ui_settings;
pub mod ui_widgets;
pub mod update;

use std::sync::Arc;

fn portable_requested() -> bool {
    if let Some(value) = std::env::var_os("SHORTCUT_AI_PORTABLE") {
        return value == "1" || value == "true";
    }
    if std::env::var_os("SHORTCUT_AI_DATA")
        .map(|value| !value.is_empty())
        .unwrap_or(false)
    {
        return false;
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("portable.flag").exists()))
        .unwrap_or(false)
}

fn resolve_app_paths() -> Result<(shortcut_core::paths::AppPaths, bool), String> {
    let portable = portable_requested();
    if portable {
        shortcut_core::secret::set_portable(true);
        let data_dir = match std::env::var_os("SHORTCUT_AI_DATA") {
            Some(value) if !value.is_empty() => std::path::PathBuf::from(value),
            _ => {
                let exe = std::env::current_exe().map_err(|err| err.to_string())?;
                exe.parent()
                    .ok_or_else(|| "folder aplikasi tidak ditemukan".to_string())?
                    .join("data")
            }
        };
        let paths = shortcut_core::paths::AppPaths::with_data_dir(data_dir)
            .map_err(|err| err.to_string())?;
        Ok((paths, true))
    } else {
        let paths = shortcut_core::paths::AppPaths::resolve().map_err(|err| err.to_string())?;
        Ok((paths, false))
    }
}

fn uninstall_cleanup() {
    shortcut_core::secret::set_portable(false);
    shortcut_core::secret::purge_all();
    let _ = platform::set_autostart(false);
    if let Ok(paths) = shortcut_core::paths::AppPaths::resolve() {
        let exe = std::env::current_exe().ok();
        let safe = exe
            .as_ref()
            .map(|exe| !exe.starts_with(&paths.data_dir))
            .unwrap_or(true)
            && paths.data_dir.components().count() >= 3;
        if safe && paths.data_dir.exists() {
            let _ = std::fs::remove_dir_all(&paths.data_dir);
        }
    }
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--uninstall-cleanup") {
        uninstall_cleanup();
        return;
    }
    let (paths, portable) = match resolve_app_paths() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("Gagal menyiapkan folder data: {error}");
            return;
        }
    };
    logging::init(&paths);
    let first_run = !paths.config().exists();
    let show_settings = (first_run || args.iter().any(|arg| arg == "--settings"))
        && !args.iter().any(|arg| arg == "--background");

    let instance = match single_instance::SingleInstance::new("app.shortcutai.desktop") {
        Ok(instance) => instance,
        Err(error) => {
            tracing::warn!(?error, "single instance check failed");
            return;
        }
    };
    if !instance.is_single() {
        tracing::info!(
            "another Shortcut AI instance is already running; asking it to show settings"
        );
        signal_existing_instance();
        return;
    }
    let _instance = instance;
    spawn_show_settings_listener();

    let core = match shortcut_core::App::init(paths) {
        Ok(core) => Arc::new(core),
        Err(error) => {
            tracing::error!(?error, "failed to initialise core");
            return;
        }
    };
    if !portable {
        let _ = platform::set_autostart(core.config.settings().autostart);
    }
    if first_run {
        if let Err(error) = core.config.save() {
            tracing::warn!(?error, "failed to materialise config.json");
        }
    }

    // Refresh expired screen thumbnails and retention cleanup while running.
    {
        let cleanup_core = core.clone();
        events::runtime().spawn(async move {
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
    }

    let (tx, rx) = std::sync::mpsc::channel();
    events::init_events(tx);

    let icon = Arc::new(theme::load_icon());
    let root_viewport = egui::ViewportBuilder::default()
        .with_title("Shortcut AI")
        .with_inner_size([1.0, 1.0])
        .with_min_inner_size([1.0, 1.0])
        .with_position([0.0, 0.0])
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_taskbar(false)
        .with_icon(icon);
    let mut wgpu_options = eframe::WgpuConfiguration::default();
    #[cfg(windows)]
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
    }
    let options = eframe::NativeOptions {
        viewport: root_viewport,
        wgpu_options,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Shortcut AI",
        options,
        Box::new(move |cc| {
            let theme_mode = core.config.settings().theme;
            theme::apply(&cc.egui_ctx, &theme_mode);
            Ok(Box::new(app::DesktopApp::new(core, rx, show_settings)))
        }),
    );
    if let Err(error) = result {
        tracing::error!(?error, "eframe exited with error");
    }
}

#[cfg(windows)]
fn show_settings_event_name() -> Vec<u16> {
    "Local\\ShortcutAiShowSettings"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

/// Second launches signal the running instance to bring up Settings.
#[cfg(windows)]
fn signal_existing_instance() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    let name = show_settings_event_name();
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !handle.is_null() {
            let _ = SetEvent(handle);
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(windows)]
fn spawn_show_settings_listener() {
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    let name = show_settings_event_name();
    let handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if handle.is_null() {
        tracing::warn!("could not create single-instance activation event");
        return;
    }
    let handle = handle as usize;
    std::thread::spawn(move || loop {
        let result = unsafe { WaitForSingleObject(handle as *mut _, u32::MAX) };
        if result != 0 {
            break;
        }
        events::send(events::AppEvent::TraySettings);
    });
}

#[cfg(not(windows))]
fn signal_existing_instance() {}

#[cfg(not(windows))]
fn spawn_show_settings_listener() {}
