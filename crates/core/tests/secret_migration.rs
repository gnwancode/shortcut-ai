//! Migration tests: legacy Fernet keys and the Windows credential store.
//!
//! The Fernet token below was produced by the Python backend
//! (`cryptography.fernet.Fernet.encrypt`) so this pins real cross-language
//! compatibility, not just our own encoder.

use rightclick_core::paths::AppPaths;

const PYTHON_KEY: &str = "JojUFjYf_hklIiwCN1WB3jmH3cGKhNTYZYeZqxGYZIs=";
const PYTHON_TOKEN: &str = "gAAAAABrFAcV_0dNBnrqFMuTX7MrULtJXabJ9VOtv9EfcZF_nLlk_Gff7MBzQSdECFZUwbje1wTWHuPlrYDSqjwg7i3gQBGpdcT-zixgPcdXugcQjXdpiZY=";

#[test]
fn python_fernet_token_decrypts() {
    let dir = std::env::temp_dir().join(format!("rc-fernet-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".encryption_key"), PYTHON_KEY).unwrap();
    std::fs::write(
        dir.join("keys.json"),
        format!("{{\"openai\":\"{PYTHON_TOKEN}\"}}"),
    )
    .unwrap();

    let paths = AppPaths::with_data_dir(&dir).unwrap();
    assert_eq!(
        rightclick_core::secret::read_legacy_fernet(&paths, "openai").as_deref(),
        Some("sk-python-legacy-key")
    );
    assert_eq!(
        rightclick_core::secret::read_legacy_fernet(&paths, "gemini"),
        None
    );

    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(windows)]
#[test]
fn credential_manager_roundtrip_is_utf16_safe() {
    let service = format!("shortcutai-selftest-{}", std::process::id());
    let provider = "openai";
    let secret = "sk-test-✓-1234";

    let _ = rightclick_core::secret::delete_scoped(&service, provider);
    assert!(rightclick_core::secret::write_scoped(
        &service, provider, secret
    ));
    assert_eq!(
        rightclick_core::secret::read_scoped(&service, provider).as_deref(),
        Some(secret)
    );
    assert!(rightclick_core::secret::delete_scoped(&service, provider));
    assert_eq!(
        rightclick_core::secret::read_scoped(&service, provider),
        None
    );
}
#[cfg(windows)]
#[test]
fn dpapi_roundtrip() {
    let data = b"thumbnail-\x00-\x01-\xff";
    let protected = rightclick_core::secret::protect(data).expect("protect");
    assert_ne!(protected, data);
    let plain = rightclick_core::secret::unprotect(&protected).expect("unprotect");
    assert_eq!(plain, data);
}
