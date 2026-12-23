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

pub fn run() {
    let paths = match shortcut_core::paths::AppPaths::resolve() {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("Gagal menyiapkan folder data: {error}");
            return;
        }
    };
    logging::init(&paths);
    let first_run = !paths.config().exists();
    let show_settings = first_run || std::env::args().any(|arg| arg == "--settings");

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
            theme::apply(&cc.egui_ctx);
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
