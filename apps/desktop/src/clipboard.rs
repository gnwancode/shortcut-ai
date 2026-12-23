//! Clipboard capture (text + bitmap + Explorer image file) using `arboard`.

use std::io::Cursor;

use base64::Engine;
use image::{DynamicImage, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};

const MAX_DIMENSION: u32 = 1280;
const JPEG_THRESHOLD: usize = 1_200_000;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClipboardPayload {
    pub text: String,
    pub image_base64: Option<String>,
    pub image_mime_type: Option<String>,
    pub has_image: bool,
}

pub fn capture() -> ClipboardPayload {
    let mut payload = ClipboardPayload::default();

    match arboard::Clipboard::new() {
        Ok(mut clipboard) => {
            if let Ok(text) = clipboard.get_text() {
                payload.text = text;
            }
            if let Ok(image) = clipboard.get_image() {
                tracing::info!(
                    width = image.width,
                    height = image.height,
                    "clipboard bitmap found"
                );
                if let Some((base64, mime)) =
                    encode_rgba(&image.bytes, image.width as u32, image.height as u32)
                {
                    payload.image_base64 = Some(base64);
                    payload.image_mime_type = Some(mime);
                    payload.has_image = true;
                    return payload;
                }
                tracing::warn!("clipboard bitmap could not be encoded");
            }
        }
        Err(error) => tracing::debug!(?error, "clipboard init failed"),
    }

    if let Some(path) = crate::platform::image_file_from_clipboard() {
        tracing::info!(?path, "clipboard file found");
        match encode_file(&path) {
            Some((base64, mime)) => {
                // Explorer also puts the path on the clipboard as text.
                if payload.text.trim().trim_matches('"') == path.to_string_lossy() {
                    payload.text.clear();
                }
                payload.image_base64 = Some(base64);
                payload.image_mime_type = Some(mime);
                payload.has_image = true;
            }
            None => tracing::warn!(?path, "clipboard image file could not be encoded"),
        }
    }

    payload
}

pub fn copy_text(text: &str) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|err| err.to_string())?;
    clipboard
        .set_text(text.to_string())
        .map_err(|err| err.to_string())
}

fn encode_file(path: &std::path::Path) -> Option<(String, String)> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let image = image::load_from_memory(&bytes).ok()?;
    encode_dynamic(image)
}

pub fn encode_dynamic(image: DynamicImage) -> Option<(String, String)> {
    let (width, height) = (image.width(), image.height());
    let image = if width.max(height) > MAX_DIMENSION {
        let scale = MAX_DIMENSION as f32 / width.max(height) as f32;
        image.resize(
            (width as f32 * scale).round().max(1.0) as u32,
            (height as f32 * scale).round().max(1.0) as u32,
            image::imageops::FilterType::Triangle,
        )
    } else {
        image
    };

    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .ok()?;

    if png.len() > JPEG_THRESHOLD {
        let mut jpeg = Vec::new();
        let rgb = image.to_rgb8();
        let encoded = {
            let mut cursor = Cursor::new(&mut jpeg);
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 82);
            encoder.encode_image(&rgb).is_ok()
        };
        if encoded && jpeg.len() < png.len() {
            return Some((to_base64(&jpeg), "image/jpeg".to_string()));
        }
    }

    Some((to_base64(&png), "image/png".to_string()))
}

fn encode_rgba(rgba: &[u8], width: u32, height: u32) -> Option<(String, String)> {
    if width == 0 || height == 0 {
        return None;
    }
    let buffer = RgbaImage::from_raw(width, height, rgba.to_vec())?;
    encode_dynamic(DynamicImage::ImageRgba8(buffer))
}

pub fn to_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}
