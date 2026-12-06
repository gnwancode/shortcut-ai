//! Clipboard capture: text, bitmap image, or an image file copied in Explorer.

use std::io::Cursor;

use base64::Engine;
use image::{DynamicImage, ImageFormat, RgbaImage};
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::platform;
use crate::state::ClipboardPayload;

const MAX_DIMENSION: u32 = 1280;
const JPEG_THRESHOLD: usize = 1_200_000;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

pub fn capture(app: &AppHandle) -> ClipboardPayload {
    let text = app.clipboard().read_text().unwrap_or_default();
    tracing::debug!(chars = text.chars().count(), "clipboard text read");
    let mut payload = ClipboardPayload {
        text,
        ..Default::default()
    };

    match app.clipboard().read_image() {
        Ok(image) => {
            tracing::info!(
                width = image.width(),
                height = image.height(),
                "clipboard bitmap found"
            );
            if let Some((base64, mime)) = encode_rgba(image.rgba(), image.width(), image.height()) {
                payload.image_base64 = Some(base64);
                payload.image_mime_type = Some(mime);
                payload.has_image = true;
                return payload;
            }
            tracing::warn!("clipboard bitmap could not be encoded");
        }
        Err(error) => tracing::debug!(?error, "clipboard bitmap read failed"),
    }

    match platform::image_file_from_clipboard() {
        Some(path) => {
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
        None => tracing::debug!("no clipboard image file"),
    }

    payload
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

fn encode_rgba(rgba: &[u8], width: u32, height: u32) -> Option<(String, String)> {
    if width == 0 || height == 0 {
        return None;
    }
    let buffer = RgbaImage::from_raw(width, height, rgba.to_vec())?;
    encode_dynamic(DynamicImage::ImageRgba8(buffer))
}

fn encode_dynamic(image: DynamicImage) -> Option<(String, String)> {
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

fn to_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}
