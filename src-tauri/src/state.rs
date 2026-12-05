//! Shared application state for Tauri commands.

use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU64};
use std::sync::{Arc, Mutex};

use rightclick_core::App as CoreApp;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClipboardPayload {
    pub text: String,
    #[serde(default)]
    pub image_base64: Option<String>,
    #[serde(default)]
    pub image_mime_type: Option<String>,
    #[serde(default)]
    pub has_image: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActionPayload {
    pub action_id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub image_base64: Option<String>,
    #[serde(default)]
    pub image_mime_type: Option<String>,
    #[serde(default)]
    pub target_lang: Option<String>,
    #[serde(default)]
    pub user_prompt: Option<String>,
}

pub struct AppState {
    pub core: Arc<CoreApp>,
    pub cancellations: Arc<Mutex<HashMap<String, CancellationToken>>>,
    /// HWND of the window that had focus before the popup opened.
    pub target_window: Arc<AtomicIsize>,
    /// Guards against stacking multiple popup auto-hide timers.
    pub popup_generation: Arc<AtomicU64>,
    pub clipboard_payload: Arc<Mutex<Option<ClipboardPayload>>>,
    pub action_payload: Arc<Mutex<Option<ActionPayload>>>,
}

impl AppState {
    pub fn new(core: Arc<CoreApp>) -> Self {
        Self {
            core,
            cancellations: Arc::new(Mutex::new(HashMap::new())),
            target_window: Arc::new(AtomicIsize::new(0)),
            popup_generation: Arc::new(AtomicU64::new(0)),
            clipboard_payload: Arc::new(Mutex::new(None)),
            action_payload: Arc::new(Mutex::new(None)),
        }
    }
}
