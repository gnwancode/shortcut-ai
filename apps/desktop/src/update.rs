//! Signed updates from GitHub Releases (`latest.json`, verified with the
//! embedded minisign public key).
//!
//! Checking and installing are two explicit steps: the user sees the new
//! version + release notes first and confirms the download/install.

use std::path::PathBuf;

use base64::Engine;
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use serde_json::Value;

use crate::events::{self, AppEvent};

const MANIFEST_URL: &str =
    "https://github.com/gnwancode/shortcut-ai/releases/latest/download/latest.json";
const PUBKEY_B64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEQ0RkY2RDBGRDNCMTRDOTYKUldTV1RMSFREMjMvMURBdTY0SWVqb0F4cGFnaWYrRlU5TWNrZEc1Q210V2lhMXMwQ045Z0dNOHkK";
const MAX_UPDATE_BYTES: usize = 200 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub signature: String,
}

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
        let result = check_for_update().await;
        events::send(AppEvent::UpdateChecked(result));
    });
}

pub fn spawn_install(info: UpdateInfo) {
    events::runtime().spawn(async move {
        match download_and_install(&info).await {
            Ok(version) => {
                update_status(
                    format!("Pembaruan {version} siap. Installer akan dijalankan setelah aplikasi ditutup."),
                    Some(1.0),
                    true,
                    true,
                );
            }
            Err(error) => {
                update_status(format!("Gagal memasang pembaruan: {error}"), None, true, false);
            }
        }
    });
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |value: &str| -> Vec<u64> {
        value
            .trim_start_matches('v')
            .split('.')
            .map(|part| {
                part.chars()
                    .take_while(|ch| ch.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u64>()
                    .unwrap_or(0)
            })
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

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("shortcut-ai/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|err| err.to_string())
}

async fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    if shortcut_core::secret::is_portable() {
        return Err(
            "Mode portable tidak memakai updater otomatis. Unduh zip rilis terbaru secara manual."
                .to_string(),
        );
    }
    let client = build_client()?;
    let response = client
        .get(MANIFEST_URL)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let manifest: Value = response.json().await.map_err(|err| err.to_string())?;
    parse_manifest(&manifest, env!("CARGO_PKG_VERSION"))
}

fn parse_manifest(manifest: &Value, current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let version = manifest["version"]
        .as_str()
        .ok_or_else(|| "manifest tanpa versi".to_string())?
        .trim()
        .to_string();
    if !version
        .trim_start_matches('v')
        .chars()
        .all(|ch| ch.is_ascii_digit() || ch == '.')
        || version.trim_start_matches('v').is_empty()
    {
        return Err("format versi manifest tidak valid".to_string());
    }
    if !is_newer(&version, current_version) {
        return Ok(None);
    }

    let platforms = manifest["platforms"]
        .as_object()
        .ok_or_else(|| "manifest tanpa platforms".to_string())?;
    let entry = platforms
        .get("windows-x86_64-nsis")
        .or_else(|| platforms.get("windows-x86_64"))
        .or_else(|| platforms.get("windows-x86_64-msi"))
        .ok_or_else(|| "manifest tanpa paket Windows".to_string())?;
    let url = entry["url"]
        .as_str()
        .ok_or_else(|| "manifest tanpa URL".to_string())?
        .trim()
        .to_string();
    // Updates only come from the project's own GitHub release downloads.
    if !url.starts_with("https://github.com/")
        || !url.contains("/releases/download/")
        || (!url.ends_with(".exe") && !url.ends_with(".msi"))
    {
        return Err("URL pembaruan tidak diizinkan".to_string());
    }
    let signature = entry["signature"]
        .as_str()
        .ok_or_else(|| "manifest tanpa signature".to_string())?
        .trim()
        .to_string();
    validate_signature_version(&signature, &version)?;
    let notes = manifest["notes"].as_str().unwrap_or("").trim().to_string();
    Ok(Some(UpdateInfo {
        version,
        notes,
        url,
        signature,
    }))
}

async fn download_and_install(info: &UpdateInfo) -> Result<String, String> {
    let client = build_client()?;
    update_status(
        format!("Mengunduh v{}…", info.version),
        Some(0.0),
        false,
        false,
    );
    let download = client
        .get(&info.url)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    if !download.status().is_success() {
        return Err(format!("unduhan HTTP {}", download.status().as_u16()));
    }
    let total = download.content_length();
    if total.is_some_and(|size| size as usize > MAX_UPDATE_BYTES) {
        return Err("ukuran pembaruan tidak wajar".to_string());
    }
    let mut bytes = Vec::with_capacity(total.unwrap_or(4 * 1024 * 1024) as usize);
    let mut stream = download.bytes_stream();
    let mut last_report = std::time::Instant::now();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| err.to_string())?;
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_UPDATE_BYTES {
            return Err("ukuran pembaruan tidak wajar".to_string());
        }
        if let Some(total) = total.filter(|total| *total > 0) {
            if last_report.elapsed().as_millis() > 150 {
                last_report = std::time::Instant::now();
                let progress = (bytes.len() as f32 / total as f32).clamp(0.0, 1.0);
                update_status(
                    format!("Mengunduh v{}…", info.version),
                    Some(progress),
                    false,
                    false,
                );
            }
        }
    }

    update_status("Memverifikasi tanda tangan…", Some(1.0), false, false);
    verify_signature(&bytes, &info.signature)?;
    validate_signature_version(&info.signature, &info.version)?;

    let extension = if info.url.to_ascii_lowercase().ends_with(".msi") {
        "msi"
    } else {
        "exe"
    };
    let safe_version: String = info
        .version
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '.' || *ch == '-')
        .collect();
    let path: PathBuf =
        std::env::temp_dir().join(format!("shortcut-ai-update-{safe_version}.{extension}"));
    std::fs::write(&path, &bytes).map_err(|err| err.to_string())?;

    // The running executable is locked while the app is still open. Launch a
    // tiny detached batch script that waits for this process to exit before
    // running the silent installer (NSIS `/S` or msiexec `/qn`).
    let launcher = std::env::temp_dir().join(format!("shortcut-ai-update-{safe_version}.cmd"));
    let run_line = if extension == "msi" {
        format!("msiexec /i \"{}\" /qn /norestart", path.display())
    } else {
        format!("\"{}\" /S", path.display())
    };
    let script = format!(
        "@echo off\r\nping -n 3 127.0.0.1 >nul\r\n{run_line}\r\ndel \"%~f0\" >nul 2>&1\r\n"
    );
    std::fs::write(&launcher, script).map_err(|err| err.to_string())?;
    std::process::Command::new("cmd")
        .args(["/C", "start", "", "/min"])
        .arg(&launcher)
        .spawn()
        .map_err(|err| format!("gagal menjalankan installer: {err}"))?;
    Ok(info.version.clone())
}

fn decode_signature_text(signature_b64: &str) -> Result<String, String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(signature_b64.trim())
        .map_err(|err| err.to_string())?;
    String::from_utf8(raw).map_err(|err| err.to_string())
}

/// The release workflow signs with `--app-version`; the manifest version must
/// match the version embedded in the signed trusted comment.
fn validate_signature_version(signature_b64: &str, manifest_version: &str) -> Result<(), String> {
    let signature_text = decode_signature_text(signature_b64)?;
    let trusted = signature_text
        .lines()
        .find(|line| line.starts_with("trusted comment:"))
        .ok_or_else(|| "signature tanpa trusted comment".to_string())?;
    let embedded = trusted
        .split(['\t', ' '])
        .filter_map(|part| part.strip_prefix("version:"))
        .next()
        .ok_or_else(|| "signature tidak menyertakan versi".to_string())?;
    let manifest = manifest_version.trim_start_matches('v');
    let embedded = embedded.trim().trim_start_matches('v');
    if embedded != manifest {
        return Err(format!(
            "versi manifest ({manifest}) tidak cocok dengan versi yang ditandatangani ({embedded})"
        ));
    }
    Ok(())
}

fn verify_signature(bytes: &[u8], signature_b64: &str) -> Result<(), String> {
    let decode_text = |encoded: &str| -> Result<String, String> { decode_signature_text(encoded) };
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
    use super::{
        is_newer, parse_manifest, validate_signature_version, verify_signature, UpdateInfo,
    };
    use serde_json::json;

    const SIGNED_HELLO: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTV1RMSFREMjMvMUx0eThhNnZDRUd4WG04ZmRqS1hqYVU4T1ZVZzdFc0R4L3Y4YmZ5OWpoWjhoVEhOTXVxRkt5Y2F1QWd4T3dxaXZqK0VaWmVEdmJxWDdTRHBuRWVTeGdzPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQyMTIxCWZpbGU6c2lnbmVyLXRlc3QudHh0CnFvRU5CRnp3RXJkTCtaUmtiUWRhWGhQckVlUXRWek5FemhyeDJxQ0RIT2Rua2Vua25FeHFYQjZQb2pwM1c3WWZ3RURvVysvdFpCZVFXdmZMZ2REMERBPT0K";
    const SIGNED_VERSIONED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTV1RMSFREMjMvMUtvY3BVL0NHRko5ZFpXVCswSGpOemxYRUJyR0J2VDNIRHEvb1pDTWh2UjY5TGRXRXA1eVQ1Z2N6ZEhBbjRkdHlNd1hSMFgrWnJ6V3BldEI2TG92RmdZPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQyOTQyCWZpbGU6c2lnbmVyLXZlcnNpb25lZC50eHQJdmVyc2lvbjoyLjAuMApkeHhkakJkV2JHVVRFS3g5bUh3cElzRkZqS2ZQcnRjNDRRckFTU05yRnFINXJrOTJUWVVPR3owUFB1c3dNWTlyRnJLb294bXU4S0lGWjVzMThOM1FCUT09Cg==";

    #[test]
    fn verifies_tauri_minisign_signature() {
        assert!(verify_signature(b"hello", SIGNED_HELLO).is_ok());
        assert!(verify_signature(b"hello!", SIGNED_HELLO).is_err());
    }

    #[test]
    fn verifies_versioned_tauri_signature() {
        assert!(verify_signature(b"versioned", SIGNED_VERSIONED).is_ok());
        assert!(validate_signature_version(SIGNED_VERSIONED, "2.0.0").is_ok());
        assert!(validate_signature_version(SIGNED_VERSIONED, "2.0.1").is_err());
    }

    #[test]
    fn semver_comparison_orders_versions() {
        assert!(is_newer("2.1.0", "2.0.9"));
        assert!(is_newer("v2.0.10", "2.0.9"));
        assert!(!is_newer("2.0.10", "2.0.10"));
        assert!(!is_newer("1.9.9", "2.0.0"));
    }

    fn manifest(version: &str, url: &str, signature: &str) -> serde_json::Value {
        json!({
            "version": version,
            "notes": "Catatan rilis",
            "platforms": {
                "windows-x86_64-nsis": {
                    "url": url,
                    "signature": signature
                }
            }
        })
    }

    #[test]
    fn manifest_requires_newer_version_valid_url_and_matching_signed_version() {
        let url = "https://github.com/gnwancode/shortcut-ai/releases/download/v2.0.0/Shortcut.AI_2.0.0_x64-setup.exe";
        let parsed = parse_manifest(&manifest("2.0.0", url, SIGNED_VERSIONED), "1.9.0")
            .unwrap()
            .unwrap();
        assert_eq!(parsed.version, "2.0.0");
        assert_eq!(parsed.notes, "Catatan rilis");
        assert!(
            parse_manifest(&manifest("2.0.0", url, SIGNED_VERSIONED), "2.0.0")
                .unwrap()
                .is_none()
        );
        assert!(parse_manifest(
            &manifest("2.0.0", "https://evil.example/update.exe", SIGNED_VERSIONED),
            "1.0.0"
        )
        .is_err());
        assert!(parse_manifest(&manifest("2.0.1", url, SIGNED_VERSIONED), "1.0.0").is_err());
        let _ = std::mem::size_of::<UpdateInfo>();
    }
}
