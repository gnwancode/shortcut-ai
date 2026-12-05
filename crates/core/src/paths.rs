//! Filesystem locations.
//!
//! The layout is intentionally identical to the Python backend so existing
//! installs keep their settings, prompts, history and credentials.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::Result;

pub const APP_DIR_NAME: &str = ".rightclick-ai";

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
}

impl AppPaths {
    /// `RIGHTCLICK_AI_DATA` wins; otherwise `%USERPROFILE%\.rightclick-ai`.
    pub fn resolve() -> Result<Self> {
        let data_dir = match env::var_os("RIGHTCLICK_AI_DATA") {
            Some(dir) if !dir.is_empty() => PathBuf::from(dir),
            _ => home_dir().join(APP_DIR_NAME),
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
