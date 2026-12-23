//! Signed updates from GitHub Releases (`latest.json`, verified with the
//! embedded minisign public key).

use std::path::PathBuf;

use base64::Engine;
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use serde_json::Value;

use crate::events::{self, AppEvent};

const MANIFEST_URL: &str =
    "https://github.com/gnwancode/shortcut-ai/releases/latest/download/latest.json";
const PUBKEY_B64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEQ0RkY2RDBGRDNCMTRDOTYKUldTV1RMSFREMjMvMURBdTY0SWVqb0F4cGFnaWYrRlU5TWNrZEc1Q210V2lhMXMwQ045Z0dNOHkK";

fn update_status(status: impl Into<String>, progress: Option<f32>, finished: bool, exit: bool) {
    events::send(AppEvent::Update {
        status: status.into(),
        progress,
        finished,
        exit,
    });
}

pub fn spawn_check() {
    events::runtime().spawn(async move {
        update_status("Memeriksa pembaruan…", None, false, false);
        match check_and_install().await {
            Ok(Some(version)) => {
                update_status(
                    format!("Pembaruan {version} diunduh. Installer sudah dijalankan."),
                    Some(1.0),
                    true,
                    true,
                );
            }
            Ok(None) => {
                let current = env!("CARGO_PKG_VERSION");
                update_status(
                    format!("Kamu sudah memakai versi terbaru ({current})."),
                    None,
                    true,
                    false,
                );
            }
            Err(error) => {
                update_status(format!("Gagal memperbarui: {error}"), None, true, false);
            }
        }
    });
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |value: &str| -> Vec<u64> {
        value
            .trim_start_matches('v')
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let a = parse(candidate);
    let b = parse(current);
    for index in 0..a.len().max(b.len()) {
        let left = a.get(index).copied().unwrap_or(0);
        let right = b.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

async fn check_and_install() -> Result<Option<String>, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("shortcut-ai/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|err| err.to_string())?;

    let response = client
        .get(MANIFEST_URL)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let manifest: Value = response.json().await.map_err(|err| err.to_string())?;
    let version = manifest["version"]
        .as_str()
        .ok_or_else(|| "manifest tanpa versi".to_string())?
        .to_string();
    if !is_newer(&version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }

    let platforms = manifest["platforms"]
        .as_object()
        .ok_or_else(|| "manifest tanpa platforms".to_string())?;
    let entry = platforms
        .get("windows-x86_64-msi")
        .or_else(|| platforms.get("windows-x86_64-nsis"))
        .or_else(|| platforms.get("windows-x86_64"))
        .ok_or_else(|| "manifest tanpa paket Windows".to_string())?;
    let url = entry["url"]
        .as_str()
        .ok_or_else(|| "manifest tanpa URL".to_string())?
        .to_string();
    let signature_b64 = entry["signature"]
        .as_str()
        .ok_or_else(|| "manifest tanpa signature".to_string())?
        .to_string();

    update_status(format!("Mengunduh v{version}…"), Some(0.0), false, false);
    let download = client
        .get(&url)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    if !download.status().is_success() {
        return Err(format!("unduhan HTTP {}", download.status().as_u16()));
    }
    let total = download.content_length();
    let mut bytes = Vec::with_capacity(total.unwrap_or(4 * 1024 * 1024) as usize);
    let mut stream = download.bytes_stream();
    let mut last_report = std::time::Instant::now();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| err.to_string())?;
        bytes.extend_from_slice(&chunk);
        if let Some(total) = total.filter(|total| *total > 0) {
            if last_report.elapsed().as_millis() > 150 {
                last_report = std::time::Instant::now();
                let progress = (bytes.len() as f32 / total as f32).clamp(0.0, 1.0);
                update_status(
                    format!("Mengunduh v{version}…"),
                    Some(progress),
                    false,
                    false,
                );
            }
        }
    }
    if bytes.len() > 200 * 1024 * 1024 {
        return Err("ukuran pembaruan tidak wajar".to_string());
    }

    update_status("Memverifikasi tanda tangan…", Some(1.0), false, false);
    verify_signature(&bytes, &signature_b64)?;

    let extension = if url.to_ascii_lowercase().ends_with(".msi") {
        "msi"
    } else {
        "exe"
    };
    let path: PathBuf =
        std::env::temp_dir().join(format!("shortcut-ai-update-{version}.{extension}"));
    std::fs::write(&path, &bytes).map_err(|err| err.to_string())?;

    // The running executable is locked while the app is still open. Launch a
    // tiny detached batch script that waits for this process to exit before
    // running the silent installer (NSIS `/S` or msiexec `/qn`).
    let launcher = std::env::temp_dir().join(format!("shortcut-ai-update-{version}.cmd"));
    let run_line = if extension == "msi" {
        format!("msiexec /i \"{}\" /qn /norestart", path.display())
    } else {
        format!("\"{}\" /S", path.display())
    };
    let script = format!("@echo off\r\nping -n 3 127.0.0.1 >nul\r\n{run_line}\r\n");
    std::fs::write(&launcher, script).map_err(|err| err.to_string())?;
    std::process::Command::new("cmd")
        .args(["/C", "start", "", "/min"])
        .arg(&launcher)
        .spawn()
        .map_err(|err| format!("gagal menjalankan installer: {err}"))?;
    Ok(Some(version))
}

fn verify_signature(bytes: &[u8], signature_b64: &str) -> Result<(), String> {
    let decode_text = |encoded: &str| -> Result<String, String> {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(encoded.trim())
            .map_err(|err| err.to_string())?;
        String::from_utf8(raw).map_err(|err| err.to_string())
    };
    let pubkey_text = decode_text(PUBKEY_B64)?;
    let public_key = PublicKey::decode(&pubkey_text).map_err(|err| err.to_string())?;
    let signature_text = decode_text(signature_b64)?;
    let signature = Signature::decode(&signature_text).map_err(|err| err.to_string())?;
    public_key
        .verify(bytes, &signature, true)
        .map_err(|err| format!("tanda tangan tidak valid: {err}"))
}

#[cfg(test)]
mod tests {
    use super::verify_signature;

    #[test]
    fn verifies_tauri_minisign_signature() {
        // Tauri CLI `signer sign` writes a base64-encoded minisign signature
        // into `<file>.sig`; that file content is what latest.json carries in
        // `platforms.*.signature`. It was produced for the 5-byte payload
        // "hello" with the project's release key, whose public half is embedded
        // in PUBKEY_B64.
        let signature = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTV1RMSFREMjMvMUx0eThhNnZDRUd4WG04ZmRqS1hqYVU4T1ZVZzdFc0R4L3Y4YmZ5OWpoWjhoVEhOTXVxRkt5Y2F1QWd4T3dxaXZqK0VaWmVEdmJxWDdTRHBuRWVTeGdzPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQyMTIxCWZpbGU6c2lnbmVyLXRlc3QudHh0CnFvRU5CRnp3RXJkTCtaUmtiUWRhWGhQckVlUXRWek5FemhyeDJxQ0RIT2Rua2Vua25FeHFYQjZQb2pwM1c3WWZ3RURvVysvdFpCZVFXdmZMZ2REMERBPT0K";
        assert!(verify_signature(b"hello", signature).is_ok());
        assert!(verify_signature(b"hello!", signature).is_err());
    }

    #[test]
    fn verifies_versioned_tauri_signature() {
        // Same key, signed with `--app-version 2.0.0` like the release
        // workflow does for the installer.
        let signature = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTV1RMSFREMjMvMUtvY3BVL0NHRko5ZFpXVCswSGpOemxYRUJyR0J2VDNIRHEvb1pDTWh2UjY5TGRXRXA1eVQ1Z2N6ZEhBbjRkdHlNd1hSMFgrWnJ6V3BldEI2TG92RmdZPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQyOTQyCWZpbGU6c2lnbmVyLXZlcnNpb25lZC50eHQJdmVyc2lvbjoyLjAuMApkeHhkakJkV2JHVVRFS3g5bUh3cElzRkZqS2ZQcnRjNDRRckFTU05yRnFINXJrOTJUWVVPR3owUFB1c3dNWTlyRnJLb294bXU4S0lGWjVzMThOM1FCUT09Cg==";
        assert!(verify_signature(b"versioned", signature).is_ok());
    }
}
