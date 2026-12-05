//! Shared application state for Tauri commands.

use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU64};
use std::sync::{Arc, Mutex};

use rightclick_core::App as CoreApp;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn clipboard_payload_is_camel_case_for_the_popup() {
        let payload = ClipboardPayload {
            text: "hi".into(),
            image_base64: Some("abc".into()),
            image_mime_type: Some("image/png".into()),
            has_image: true,
        };
        let value = serde_json::to_value(payload).unwrap();
        // popup.js reads data.hasImage / data.imageBase64 / data.imageMimeType
        assert_eq!(value["hasImage"], true);
        assert_eq!(value["imageBase64"], "abc");
        assert_eq!(value["imageMimeType"], "image/png");
    }

    #[test]
    fn action_payload_stays_snake_case_for_the_result_window() {
        // popup.js builds this object and result.js reads the same keys.
        let payload: ActionPayload = serde_json::from_value(json!({
            "action_id": "explain",
            "content": "text",
            "image_base64": null,
            "image_mime_type": null,
            "target_lang": null,
            "user_prompt": null
        }))
        .unwrap();
        assert_eq!(payload.action_id, "explain");
        assert_eq!(payload.content, "text");
    }
}
