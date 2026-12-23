//! File logging with daily rotation, plus a console sink in debug builds.

use std::fs;

use shortcut_core::paths::AppPaths;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;

pub fn init(paths: &AppPaths) {
    let log_dir = paths.log_dir();
    let _ = fs::create_dir_all(&log_dir);

    // A blocking writer keeps logs complete even if the process is killed
    // shortly after start (the non-blocking guard is never dropped in a static).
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
