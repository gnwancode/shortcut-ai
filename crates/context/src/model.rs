//! Serializable screen-context types shared with the desktop shell.

use serde::{Deserialize, Serialize};

use crate::capture::CapturedImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSource {
    Uia,
    Ocr,
    None,
}

impl TextSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uia => "uia",
            Self::Ocr => "ocr",
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Timings {
    pub info_ms: u64,
    pub uia_ms: u64,
    pub ocr_ms: u64,
    pub capture_ms: u64,
    pub redact_ms: u64,
    pub encode_ms: u64,
    pub total_ms: u64,
    pub uia_nodes: usize,
    pub text_chars: usize,
    pub ocr_chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenContext {
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub url: Option<String>,
    pub selection: Option<String>,
    pub visible_text: String,
    pub text_source: TextSource,
    pub redactions: usize,
    pub width: u32,
    pub height: u32,
    pub timings: Timings,
}

#[derive(Debug, Clone)]
pub struct ScreenCapture {
    pub context: ScreenContext,
    /// Raw pixels kept in Rust memory. The JPEG is only encoded when the user
    /// picks an action that needs vision, so the capsule stays fast.
    pub image: Option<CapturedImage>,
    /// Small preview thumbnail for the capsule / history.
    pub thumb_jpeg: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct CaptureOptions {
    pub include_image: bool,
    pub ocr: bool,
    pub force_ocr: bool,
    pub redact: bool,
    pub denylist: Vec<String>,
    pub uia_budget_ms: u64,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self {
            include_image: true,
            ocr: true,
            force_ocr: false,
            redact: true,
            denylist: Vec::new(),
            uia_budget_ms: 300,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WindowInfo {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}
