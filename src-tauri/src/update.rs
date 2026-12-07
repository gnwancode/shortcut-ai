use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

#[derive(Clone, Serialize)]
struct UpdateProgress {
    downloaded: usize,
    total: Option<u64>,
}

/// Check GitHub Releases, verify the signature, install and relaunch.
#[tauri::command]
pub async fn check_and_install_update(app: AppHandle) -> Result<String, String> {
    let updater = app
        .updater()
        .map_err(|err| format!("Pembaruan tidak tersedia: {err}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|err| format!("Gagal memeriksa pembaruan: {err}"))?
    else {
        return Ok("Kamu sudah memakai versi terbaru.".to_string());
    };

    let version = update.version.clone();
    let handle = app.clone();
    update
        .download_and_install(
            move |downloaded, total| {
                let _ = handle.emit("update-progress", UpdateProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|err| format!("Gagal memasang pembaruan: {err}"))?;

    let _ = app.emit("update-ready", version);
    app.restart();
}
