//! Filesystem locations.
//!
//! The layout is intentionally identical to the Python backend so existing
//! installs keep their settings, prompts, history and credentials.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::Result;

pub const APP_DIR_NAME: &str = ".shortcut-ai";
pub const LEGACY_APP_DIR_NAME: &str = ".rightclick-ai";

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
}

impl AppPaths {
    /// `SHORTCUT_AI_DATA` wins, then the legacy `RIGHTCLICK_AI_DATA`;
    /// otherwise `%USERPROFILE%\.shortcut-ai`, moving `.rightclick-ai` once.
    pub fn resolve() -> Result<Self> {
        let data_dir =
            match env::var_os("SHORTCUT_AI_DATA").or_else(|| env::var_os("RIGHTCLICK_AI_DATA")) {
                Some(dir) if !dir.is_empty() => PathBuf::from(dir),
                _ => migrate_home_dir(),
            };
        fs::create_dir_all(&data_dir)?;
        Ok(Self { data_dir })
    }

    pub fn with_data_dir(dir: impl Into<PathBuf>) -> Result<Self> {
        let data_dir = dir.into();
        fs::create_dir_all(&data_dir)?;
        Ok(Self { data_dir })
    }

    pub fn config(&self) -> PathBuf {
        self.data_dir.join("config.json")
    }

    pub fn prompts(&self) -> PathBuf {
        self.data_dir.join("custom_prompts.json")
    }

    pub fn history(&self) -> PathBuf {
        self.data_dir.join("history.db")
    }

    /// Legacy Fernet fallback store written by the Python backend.
    pub fn legacy_keys(&self) -> PathBuf {
        self.data_dir.join("keys.json")
    }

    /// Legacy Fernet master key written by the Python backend.
    pub fn legacy_encryption_key(&self) -> PathBuf {
        self.data_dir.join(".encryption_key")
    }

    pub fn log_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
}

fn migrate_home_dir() -> PathBuf {
    let home = home_dir();
    let current = home.join(APP_DIR_NAME);
    let legacy = home.join(LEGACY_APP_DIR_NAME);
    if !current.exists() && legacy.exists() {
        if let Err(err) = migrate_dir(&legacy, &current) {
            tracing::warn!(?err, "failed to move legacy data directory");
        } else {
            tracing::info!(?current, "moved legacy data directory");
        }
    }
    current
}

fn migrate_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            tracing::warn!(?rename_err, "rename failed; copying data directory");
            copy_dir(from, to)
        }
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn home_dir() -> PathBuf {
    for key in ["USERPROFILE", "HOME"] {
        if let Some(value) = env::var_os(key) {
            if !value.is_empty() {
                return PathBuf::from(value);
            }
        }
    }
    Path::new(".").to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_legacy_data_directory() {
        let base = env::temp_dir().join(format!("shortcut-ai-paths-{}", std::process::id()));
        let old = base.join(LEGACY_APP_DIR_NAME);
        let new = base.join(APP_DIR_NAME);
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("config.json"), "{}").unwrap();

        migrate_dir(&old, &new).unwrap();

        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "{}");
        assert!(!old.exists());
        let _ = fs::remove_dir_all(&base);
    }
}
