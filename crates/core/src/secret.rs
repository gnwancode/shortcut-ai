//! OS-native secret storage.
//!
//! Windows: Credential Manager via `CredReadW`/`CredWriteW`, matching the
//! naming and encoding used by Python's `keyring` (`WinVaultKeyring`):
//!
//! * target `shortcut-ai` holds the first provider, with `UserName` = provider
//! * target `provider@shortcut-ai` is used when the first name is taken
//! * the blob is UTF-16LE with a BOM (Python's `str.encode("utf-16")`)
//!
//! v1.0 moves the legacy `rightclick-ai` entries to `shortcut-ai` once.
//! The legacy Fernet store (`keys.json` + `.encryption_key`) is read once so
//! existing users never have to re-enter an API key.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use crate::paths::AppPaths;

const SERVICE: &str = "shortcut-ai";
const LEGACY_SERVICE: &str = "rightclick-ai";
const DB_KEY_PROVIDER: &str = "history-db-key";
static PORTABLE: AtomicBool = AtomicBool::new(false);
const LEGACY_PROVIDERS: [&str; 6] = [
    "openai",
    "gemini",
    "anthropic",
    "openrouter",
    "opencode",
    "ollama",
];

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init(data_dir: PathBuf) {
    let _ = DATA_DIR.set(data_dir);
}

/// Portable builds keep secrets in a DPAPI-protected file inside the data
/// directory instead of the machine-wide Windows Credential Manager.
pub fn set_portable(enabled: bool) {
    PORTABLE.store(enabled, Ordering::SeqCst);
}

pub fn is_portable() -> bool {
    PORTABLE.load(Ordering::SeqCst)
}

pub fn read(provider: &str) -> Option<String> {
    if is_portable() {
        return portable::read(provider);
    }
    platform::read(SERVICE, provider)
}

pub fn write(provider: &str, secret: &str) -> bool {
    if is_portable() {
        return portable::write(provider, secret);
    }
    platform::write(SERVICE, provider, secret)
}

pub fn delete(provider: &str) -> bool {
    if is_portable() {
        return portable::delete(provider);
    }
    platform::delete(SERVICE, provider)
}

/// Random 256-bit key (hex encoded) used for the encrypted history database.
pub fn database_key() -> Result<String, String> {
    if let Some(existing) = read(DB_KEY_PROVIDER) {
        let trimmed = existing.trim().to_string();
        if trimmed.len() == 64 && trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Ok(trimmed);
        }
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|err| format!("gagal membuat kunci riwayat: {err}"))?;
    let key: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    if !write(DB_KEY_PROVIDER, &key) {
        return Err("gagal menyimpan kunci enkripsi riwayat".to_string());
    }
    Ok(key)
}

/// Remove all Shortcut AI credentials for the current storage backend.
pub fn purge_all() {
    if is_portable() {
        let _ = portable::clear();
        return;
    }
    let mut providers: Vec<&str> = vec![DB_KEY_PROVIDER, "ollama"];
    providers.extend(crate::config::PROVIDER_NAMES.iter().copied());
    for provider in providers {
        let _ = platform::delete(SERVICE, provider);
        let _ = platform::delete(LEGACY_SERVICE, provider);
    }
}

/// DPAPI-protected JSON map (`provider -> secret`) for portable mode.
mod portable {
    use super::*;

    fn store_path() -> Option<PathBuf> {
        DATA_DIR.get().map(|dir| dir.join("secrets.dat"))
    }

    fn load() -> std::collections::BTreeMap<String, String> {
        let Some(path) = store_path() else {
            return Default::default();
        };
        let Ok(encrypted) = fs::read(path) else {
            return Default::default();
        };
        let Some(plain) = super::unprotect(&encrypted) else {
            tracing::warn!("could not decrypt portable secrets file");
            return Default::default();
        };
        serde_json::from_slice(&plain).unwrap_or_default()
    }

    fn save(map: &std::collections::BTreeMap<String, String>) -> bool {
        let Some(path) = store_path() else {
            return false;
        };
        let Ok(plain) = serde_json::to_vec(map) else {
            return false;
        };
        let Some(encrypted) = super::protect(&plain) else {
            return false;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("dat.tmp");
        if fs::write(&tmp, encrypted).is_err() {
            return false;
        }
        fs::rename(&tmp, &path).is_ok()
    }

    pub fn read(provider: &str) -> Option<String> {
        load().get(provider).cloned()
    }

    pub fn write(provider: &str, secret: &str) -> bool {
        let mut map = load();
        map.insert(provider.to_string(), secret.to_string());
        save(&map)
    }

    pub fn delete(provider: &str) -> bool {
        let mut map = load();
        let removed = map.remove(provider).is_some();
        if removed {
            let _ = save(&map);
        }
        removed
    }

    pub fn clear() -> bool {
        let Some(path) = store_path() else {
            return false;
        };
        let _ = fs::remove_file(path);
        true
    }
}

/// Scoped variants used by tests so they never touch real provider entries.
#[doc(hidden)]
pub fn read_scoped(service: &str, provider: &str) -> Option<String> {
    platform::read(service, provider)
}

#[doc(hidden)]
pub fn write_scoped(service: &str, provider: &str, secret: &str) -> bool {
    platform::write(service, provider, secret)
}

#[doc(hidden)]
pub fn delete_scoped(service: &str, provider: &str) -> bool {
    platform::delete(service, provider)
}

/// Move provider keys from the old service name to the new one. Runs once per
/// launch and is cheap (six CredRead calls).
pub fn migrate_legacy() {
    if is_portable() {
        return;
    }
    migrate_between(LEGACY_SERVICE, SERVICE);
}

fn migrate_between(old_service: &str, new_service: &str) {
    let mut moved = 0usize;
    for provider in LEGACY_PROVIDERS {
        let Some(secret) = platform::read(old_service, provider) else {
            continue;
        };
        let stored = if platform::read(new_service, provider).is_some() {
            true
        } else {
            platform::write(new_service, provider, &secret)
        };
        if stored {
            let _ = platform::delete(old_service, provider);
            moved += 1;
        }
    }
    if moved > 0 {
        tracing::info!(moved, "migrated provider credentials");
    }
}

/// Decrypt a key left behind by the Python Fernet fallback, if any.
pub fn read_legacy_fernet(paths: &AppPaths, provider: &str) -> Option<String> {
    let store = fs::read_to_string(paths.legacy_keys()).ok()?;
    let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&store).ok()?;
    let token = map.get(provider)?.as_str()?;
    let key = fs::read_to_string(paths.legacy_encryption_key()).ok()?;
    let fernet = fernet::Fernet::new(key.trim())?;
    let plaintext = fernet.decrypt(token).ok()?;
    String::from_utf8(plaintext).ok()
}

/// Move any remaining Fernet keys from `keys.json` into the OS credential
/// store, then delete the legacy files. Existing installs keep their keys, and
/// the plaintext key material is no longer left behind in the data folder.
pub fn cleanup_legacy_files(paths: &AppPaths) {
    let keys_path = paths.legacy_keys();
    let Ok(raw) = fs::read_to_string(&keys_path) else {
        return;
    };
    let Ok(map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&raw) else {
        return;
    };
    if map.is_empty() {
        return;
    }
    for provider in map.keys() {
        if read(provider).is_none() {
            if let Some(value) = read_legacy_fernet(paths, provider) {
                if !value.trim().is_empty() {
                    let _ = write(provider, &value);
                }
            }
        }
    }
    if map.keys().any(|provider| read(provider).is_none()) {
        tracing::warn!("legacy fernet store still has unmigrated provider keys");
        return;
    }
    let _ = fs::remove_file(&keys_path);
    let _ = fs::remove_file(paths.legacy_encryption_key());
    tracing::info!("legacy fernet credential files removed after migration");
}

/// Encrypt a small payload with DPAPI (per-user, per-machine).
#[cfg(windows)]
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};

    if data.is_empty() {
        return None;
    }
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut output: CRYPT_INTEGER_BLOB = std::mem::zeroed();
        let ok = CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut output,
        );
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as *mut core::ffi::c_void);
        Some(bytes)
    }
}

/// Decrypt a DPAPI payload created by [`protect`].
#[cfg(windows)]
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

    if data.is_empty() {
        return None;
    }
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut output: CRYPT_INTEGER_BLOB = std::mem::zeroed();
        let mut description: *mut u16 = std::ptr::null_mut();
        let ok = CryptUnprotectData(
            &input,
            &mut description,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut output,
        );
        if !description.is_null() {
            LocalFree(description as *mut core::ffi::c_void);
        }
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as *mut core::ffi::c_void);
        Some(bytes)
    }
}

#[cfg(not(windows))]
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

#[cfg(not(windows))]
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

#[cfg(windows)]
mod platform {
    use std::ptr;

    use windows_sys::core::PCWSTR;
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn pwstr_to_string(value: *const u16) -> String {
        if value.is_null() {
            return String::new();
        }
        let mut length = 0usize;
        while *value.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(value, length))
    }

    #[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
    fn decode_blob(blob: &[u8]) -> String {
        if blob.len() >= 2 && blob[0] == 0xFF && blob[1] == 0xFE {
            return decode_utf16le(&blob[2..]);
        }
        // No BOM: if the buffer is even and mostly interleaved NULs, it is UTF-16LE.
        if blob.len().is_multiple_of(2) && blob.chunks_exact(2).any(|pair| pair[1] == 0) {
            return decode_utf16le(blob);
        }
        String::from_utf8_lossy(blob).into_owned()
    }

    #[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
    fn decode_utf16le(bytes: &[u8]) -> String {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_string()
    }

    unsafe fn read_raw(target: &str) -> Option<(String, String)> {
        let target_wide = wide(target);
        let mut credential: *mut CREDENTIALW = ptr::null_mut();
        let ok = CredReadW(
            target_wide.as_ptr() as PCWSTR,
            CRED_TYPE_GENERIC,
            0,
            &mut credential,
        );
        if ok == 0 || credential.is_null() {
            return None;
        }
        let entry = &*credential;
        let user = pwstr_to_string(entry.UserName);
        let blob = if entry.CredentialBlob.is_null() || entry.CredentialBlobSize == 0 {
            String::new()
        } else {
            let bytes =
                std::slice::from_raw_parts(entry.CredentialBlob, entry.CredentialBlobSize as usize);
            decode_blob(bytes)
        };
        CredFree(credential as *const _);
        Some((user, blob))
    }

    unsafe fn write_raw(target: &str, user: &str, secret: &str) -> bool {
        let mut target_wide = wide(target);
        let mut user_wide = wide(user);

        let mut blob: Vec<u8> = Vec::with_capacity(secret.len() * 2 + 2);
        blob.extend_from_slice(&[0xFF, 0xFE]);
        for unit in secret.encode_utf16() {
            blob.extend_from_slice(&unit.to_le_bytes());
        }

        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target_wide.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: user_wide.as_mut_ptr(),
            ..Default::default()
        };

        CredWriteW(&credential, 0) != 0
    }

    pub fn read(service: &str, provider: &str) -> Option<String> {
        unsafe {
            // 1) shared target, only if it belongs to this provider
            if let Some((user, secret)) = read_raw(service) {
                if user == provider && !secret.is_empty() {
                    return Some(secret);
                }
            }
            // 2) compound target used when the shared name was taken
            let compound = format!("{provider}@{service}");
            if let Some((_, secret)) = read_raw(&compound) {
                if !secret.is_empty() {
                    return Some(secret);
                }
            }
            None
        }
    }

    pub fn write(service: &str, provider: &str, secret: &str) -> bool {
        unsafe {
            let target = match read_raw(service) {
                Some((user, _)) if user != provider => format!("{provider}@{service}"),
                _ => service.to_string(),
            };
            write_raw(&target, provider, secret)
        }
    }

    pub fn delete(service: &str, provider: &str) -> bool {
        unsafe {
            let mut removed = false;
            let compound = format!("{provider}@{service}");
            for target in [compound.as_str(), service] {
                if let Some((user, _)) = read_raw(target) {
                    if target == service && user != provider {
                        continue;
                    }
                }
                let target_wide = wide(target);
                if CredDeleteW(target_wide.as_ptr() as PCWSTR, CRED_TYPE_GENERIC, 0) != 0 {
                    removed = true;
                }
            }
            removed
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::DATA_DIR;
    use std::fs;
    use std::path::PathBuf;

    fn store_path() -> PathBuf {
        DATA_DIR
            .get()
            .cloned()
            .unwrap_or_else(std::env::temp_dir)
            .join("credentials.json")
    }

    fn load() -> serde_json::Map<String, serde_json::Value> {
        fs::read_to_string(store_path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn save(map: &serde_json::Map<String, serde_json::Value>) -> bool {
        let Ok(bytes) = serde_json::to_vec(map) else {
            return false;
        };
        let path = store_path();
        let _ = fs::create_dir_all(path.parent().unwrap_or(&path));
        let ok = fs::write(&path, bytes).is_ok();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        ok
    }

    pub fn read(service: &str, provider: &str) -> Option<String> {
        load()
            .get(&format!("{provider}@{service}"))
            .and_then(|value| value.as_str())
            .map(str::to_string)
    }

    pub fn write(service: &str, provider: &str, secret: &str) -> bool {
        let mut map = load();
        map.insert(
            format!("{provider}@{service}"),
            serde_json::Value::String(secret.to_string()),
        );
        save(&map)
    }

    pub fn delete(service: &str, provider: &str) -> bool {
        let mut map = load();
        map.remove(&format!("{provider}@{service}"));
        save(&map)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_credentials() {
        let tag = std::process::id();
        let old = format!("shortcut-ai-test-old-{tag}");
        let new = format!("shortcut-ai-test-new-{tag}");
        let _ = delete_scoped(&old, "openai");
        let _ = delete_scoped(&new, "openai");

        assert!(write_scoped(&old, "openai", "sk-test-123"));
        migrate_between(&old, &new);

        assert_eq!(read_scoped(&new, "openai").as_deref(), Some("sk-test-123"));
        assert!(read_scoped(&old, "openai").is_none());
        let _ = delete_scoped(&new, "openai");
    }
}
