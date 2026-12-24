//! File logging with daily rotation, plus a console sink in debug builds.

use std::fs;

use shortcut_core::paths::AppPaths;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;

pub fn init(paths: &AppPaths) {
    init_with_retention(paths, 14);
}

fn cleanup_old_logs(log_dir: &std::path::Path, keep_days: u64) {
    let Ok(entries) = fs::read_dir(log_dir) else {
        return;
    };
    let max_age = std::time::Duration::from_secs(keep_days * 24 * 60 * 60);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("app.log.") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        if modified.elapsed().map(|age| age > max_age).unwrap_or(false) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub fn init_with_retention(paths: &AppPaths, keep_days: u64) {
    let log_dir = paths.log_dir();
    let _ = fs::create_dir_all(&log_dir);
    cleanup_old_logs(&log_dir, keep_days);
    let file_appender = tracing_appender::rolling::daily(&log_dir, "app.log");

    let filter = EnvFilter::try_from_env("SHORTCUT_AI_LOG")
        .or_else(|_| EnvFilter::try_from_env("RIGHTCLICK_AI_LOG"))
        .unwrap_or_else(|_| {
            EnvFilter::new(
                "info,shortcut_core=info,wgpu_hal=off,wgpu_core=error,egui_wgpu=warn,naga=warn",
            )
        });

    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(file_appender)
        .with_ansi(false);

    #[cfg(debug_assertions)]
    {
        let console_layer = tracing_subscriber::fmt::layer().with_ansi(true);
        let _ = tracing_subscriber::registry()
            .with(filter)
            .with(file_layer)
            .with(console_layer)
            .try_init();
    }

    #[cfg(not(debug_assertions))]
    {
        let _ = tracing_subscriber::registry()
            .with(filter)
            .with(file_layer)
            .try_init();
    }
}
