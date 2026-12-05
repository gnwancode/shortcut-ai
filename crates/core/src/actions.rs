//! Action request types and validation shared by the Tauri commands.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::provider::{Completion, ImageAttachment, Message};

pub const MAX_CONTENT_CHARS: usize = 20_000;
pub const MAX_IMAGE_BASE64_CHARS: usize = 7_000_000;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RunRequest {
    pub action_id: String,
    pub content: String,
    pub image_base64: Option<String>,
    pub image_mime_type: Option<String>,
    pub target_lang: Option<String>,
    pub user_prompt: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
}

impl RunRequest {
    pub fn validate(&self) -> Result<()> {
        if self.action_id.trim().is_empty() || self.action_id.chars().count() > 64 {
            return Err(Error::msg("Invalid action id"));
        }
        if self.content.chars().count() > MAX_CONTENT_CHARS {
            return Err(Error::msg(format!(
                "Content is too large (max {MAX_CONTENT_CHARS} characters)"
            )));
        }
        if let Some(prompt) = &self.user_prompt {
            if prompt.chars().count() > MAX_CONTENT_CHARS {
                return Err(Error::msg(format!(
                    "Prompt is too large (max {MAX_CONTENT_CHARS} characters)"
                )));
            }
        }
        if let Some(image) = &self.image_base64 {
            if image.chars().count() > MAX_IMAGE_BASE64_CHARS {
                return Err(Error::msg("Image is too large (max ~5 MB)"));
            }
        }
        if let Some(model) = &self.model {
            if model.chars().count() > 128 {
                return Err(Error::msg("Model name is too long"));
            }
        }
        Ok(())
    }

    pub fn image(&self) -> Option<ImageAttachment> {
        let base64 = self.image_base64.as_ref()?.trim();
        if base64.is_empty() {
            return None;
        }
        Some(ImageAttachment {
            base64: base64.to_string(),
            mime: self
                .image_mime_type
                .clone()
                .filter(|mime| !mime.trim().is_empty())
                .unwrap_or_else(|| "image/png".to_string()),
        })
    }

    pub fn message(&self, prompt: &str) -> Message {
        Message {
            role: "user".to_string(),
            content: prompt.to_string(),
            image: self.image(),
        }
    }

    /// Text stored in history: the selection, or the free-form prompt when the
    /// selection is empty.
    pub fn stored_content(&self) -> String {
        if !self.content.trim().is_empty() {
            self.content.clone()
        } else {
            self.user_prompt.clone().unwrap_or_default()
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunOutcome {
    pub text: String,
    pub action_id: String,
    pub provider: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<crate::provider::Usage>,
}

impl RunOutcome {
    pub fn from_completion(request: &RunRequest, completion: Completion) -> Self {
        Self {
            text: completion.text,
            action_id: request.action_id.clone(),
            provider: completion.provider,
            model: completion.model,
            usage: completion.usage,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionInfo {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub description: String,
    pub has_target_lang: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectResult {
    pub content_type: String,
    pub available_actions: Vec<ActionInfo>,
}
