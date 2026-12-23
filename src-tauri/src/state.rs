//! Shared application state for Tauri commands.

use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU64};
use std::sync::{Arc, Mutex};

use base64::Engine;
use serde::{Deserialize, Serialize};
use shortcut_context::capture::CapturedImage;
use shortcut_context::ScreenContext as CapturedScreenContext;
use shortcut_core::App as CoreApp;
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

/// One captured screen context. The raw pixels stay here until the user picks
/// a vision action; only the small thumbnail crosses IPC.
pub struct ScreenSession {
    pub id: String,
    pub context: CapturedScreenContext,
    pub image: Option<Arc<CapturedImage>>,
    pub thumb_jpeg: Option<Arc<Vec<u8>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenActionPayload {
    pub screen: bool,
    pub session_id: String,
    pub action_id: String,
    pub action_name: String,
    pub action_icon: String,
    pub user_prompt: Option<String>,
    pub target_lang: Option<String>,
    pub include_image: bool,
    pub app_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenView {
    pub session_id: String,
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub url: Option<String>,
    pub text_preview: String,
    pub text_chars: usize,
    pub text_source: String,
    pub redactions: usize,
    pub width: u32,
    pub height: u32,
    pub has_image: bool,
    pub thumb_base64: Option<String>,
    pub timings: shortcut_context::Timings,
}

impl ScreenView {
    pub fn from_capture(session_id: &str, capture: &shortcut_context::ScreenCapture) -> Self {
        Self::build(
            session_id,
            &capture.context,
            capture.image.is_some(),
            capture.thumb_jpeg.as_deref(),
        )
    }

    pub fn from_session(session: &ScreenSession) -> Self {
        Self::build(
            &session.id,
            &session.context,
            session.image.is_some(),
            session.thumb_jpeg.as_deref().map(Vec::as_slice),
        )
    }

    fn build(
        session_id: &str,
        context: &CapturedScreenContext,
        has_image: bool,
        thumb: Option<&[u8]>,
    ) -> Self {
        Self {
            session_id: session_id.to_string(),
            app: context.app.clone(),
            app_name: context.app_name.clone(),
            title: context.title.clone(),
            url: context.url.clone(),
            text_preview: context.visible_text.chars().take(800).collect(),
            text_chars: context.visible_text.chars().count(),
            text_source: context.text_source.as_str().to_string(),
            redactions: context.redactions,
            width: context.width,
            height: context.height,
            has_image,
            thumb_base64: thumb
                .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes)),
            timings: context.timings,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenLoading {
    pub app: String,
    pub app_name: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenActionView {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub description: String,
    pub needs_vision: bool,
    pub has_target_lang: bool,
}

pub struct AppState {
    pub core: Arc<CoreApp>,
    pub cancellations: Arc<Mutex<HashMap<String, CancellationToken>>>,
    /// HWND of the window that had focus before the popup opened.
    pub target_window: Arc<AtomicIsize>,
    /// Guards against stacking multiple popup auto-hide timers.
    pub popup_generation: Arc<AtomicU64>,
    /// Guards against an older background clipboard capture overwriting a newer one.
    pub clipboard_generation: Arc<AtomicU64>,
    pub clipboard_payload: Arc<Mutex<Option<ClipboardPayload>>>,
    pub action_payload: Arc<Mutex<Option<ActionPayload>>>,
    pub screen: Arc<Mutex<Option<ScreenSession>>>,
    pub screen_generation: Arc<AtomicU64>,
    pub screen_action: Arc<Mutex<Option<ScreenActionPayload>>>,
    /// HWND of the last window read by the capsule, for the Retry button.
    pub screen_target: Arc<AtomicIsize>,
    /// Last screen error/denial, so a capsule that missed the event can still
    /// show why nothing was captured.
    pub screen_notice: Arc<Mutex<Option<serde_json::Value>>>,
    /// Section requested by the popup/result before the settings window loads.
    pub settings_section: Arc<Mutex<Option<String>>>,
}

impl AppState {
    pub fn new(core: Arc<CoreApp>) -> Self {
        Self {
            core,
            cancellations: Arc::new(Mutex::new(HashMap::new())),
            target_window: Arc::new(AtomicIsize::new(0)),
            popup_generation: Arc::new(AtomicU64::new(0)),
            clipboard_generation: Arc::new(AtomicU64::new(0)),
            clipboard_payload: Arc::new(Mutex::new(None)),
            action_payload: Arc::new(Mutex::new(None)),
            screen: Arc::new(Mutex::new(None)),
            screen_generation: Arc::new(AtomicU64::new(0)),
            screen_action: Arc::new(Mutex::new(None)),
            screen_target: Arc::new(AtomicIsize::new(0)),
            screen_notice: Arc::new(Mutex::new(None)),
            settings_section: Arc::new(Mutex::new(None)),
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
        assert_eq!(value["hasImage"], true);
        assert_eq!(value["imageBase64"], "abc");
        assert_eq!(value["imageMimeType"], "image/png");
    }

    #[test]
    fn action_payload_stays_snake_case_for_the_result_window() {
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

    #[test]
    fn screen_action_payload_serializes_for_the_result_window() {
        let payload = ScreenActionPayload {
            screen: true,
            session_id: "s1".into(),
            action_id: "screen_explain".into(),
            action_name: "Jelaskan Layar".into(),
            action_icon: "🖥️".into(),
            user_prompt: None,
            target_lang: None,
            include_image: false,
            app_label: "Chrome · Example".into(),
        };
        let value = serde_json::to_value(payload).unwrap();
        assert_eq!(value["screen"], true);
        assert_eq!(value["session_id"], "s1");
        assert_eq!(value["app_label"], "Chrome · Example");
    }
}
