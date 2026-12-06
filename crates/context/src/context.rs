//! Assemble a `ScreenContext` from window metadata, UI Automation, OCR and a
//! screenshot. This is the only entry point the desktop shell needs.

use std::time::Instant;

use crate::capture;
use crate::error::{ContextError, Result};
use crate::foreground;
use crate::model::{CaptureOptions, ScreenCapture, ScreenContext, TextSource, Timings};
use crate::{ocr, privacy, uia};

const MAX_CHARS: usize = 16_000;
const OCR_THRESHOLD: usize = 200;

pub fn capture_active_window(options: &CaptureOptions) -> Result<ScreenCapture> {
    let hwnd = foreground::foreground_window();
    capture_window(hwnd, options)
}

pub fn capture_window(hwnd: isize, options: &CaptureOptions) -> Result<ScreenCapture> {
    capture_window_inner(hwnd, options, None, None, 0)
}

/// Capture with UI Automation already extracted. The shell runs UIA before the
/// capsule takes focus (browsers only expose page text while foreground), then
/// hands the result here to avoid reading the tree twice.
pub fn capture_window_with_uia(
    hwnd: isize,
    options: &CaptureOptions,
    uia: uia::UiaResult,
    uia_ms: u64,
) -> Result<ScreenCapture> {
    capture_window_inner(hwnd, options, Some((uia, uia_ms)), None, 0)
}

/// Capture with both UIA and pixels already read, so the capsule can be hidden
/// while the image is taken and OCR never sees the capsule covering the app.
#[allow(clippy::too_many_arguments)]
pub fn capture_window_prepared(
    hwnd: isize,
    options: &CaptureOptions,
    uia: uia::UiaResult,
    uia_ms: u64,
    image: Option<capture::CapturedImage>,
    capture_ms: u64,
) -> Result<ScreenCapture> {
    capture_window_inner(hwnd, options, Some((uia, uia_ms)), image, capture_ms)
}

fn capture_window_inner(
    hwnd: isize,
    options: &CaptureOptions,
    precomputed_uia: Option<(uia::UiaResult, u64)>,
    precomputed_image: Option<capture::CapturedImage>,
    precomputed_capture_ms: u64,
) -> Result<ScreenCapture> {
    let started = Instant::now();
    let info_started = Instant::now();
    let info = foreground::window_info(hwnd).ok_or(ContextError::NoWindow)?;
    let info_ms = info_started.elapsed().as_millis() as u64;

    if info.pid == std::process::id() {
        return Err(ContextError::Unavailable(
            "jendela milik Shortcut AI".to_string(),
        ));
    }
    if privacy::is_denied(&info.app, &options.denylist) {
        return Err(ContextError::Denied(info.app_name));
    }

    let (uia, uia_ms) = match precomputed_uia {
        Some((uia, ms)) => (uia, ms),
        None => {
            let uia_started = Instant::now();
            let uia = uia::extract(hwnd, info.pid, options.uia_budget_ms);
            (uia, uia_started.elapsed().as_millis() as u64)
        }
    };

    let (image, capture_ms) = match precomputed_image {
        Some(image) => (Some(image), precomputed_capture_ms),
        None => {
            let capture_started = Instant::now();
            let image =
                capture::capture_window(hwnd, (info.left, info.top, info.right, info.bottom));
            (image, capture_started.elapsed().as_millis() as u64)
        }
    };

    let mut text = uia.text;
    let mut source = if text.trim().is_empty() {
        TextSource::None
    } else {
        TextSource::Uia
    };
    let mut ocr_ms = 0u64;
    let mut ocr_chars = 0usize;
    let browser = matches!(
        info.app.to_ascii_lowercase().as_str(),
        "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "arc.exe"
            | "vivaldi.exe"
    );

    // Browsers often expose only their own chrome through UIA until renderer
    // accessibility has been activated. OCR the pixels when no document was
    // found, even if the toolbar produced a few hundred characters.
    let needs_ocr = options.force_ocr
        || text.trim().chars().count() < OCR_THRESHOLD
        || (browser && !uia.document_found);

    if options.ocr && needs_ocr {
        if let Some(image) = &image {
            let ocr_started = Instant::now();
            if let Some(ocr_text) = ocr::recognize(image) {
                let ocr_text = ocr_text.trim().to_string();
                ocr_chars = ocr_text.chars().count();
                // For a browser without a Document, the UIA text is only the
                // toolbar; the OCR text is the actual page. Prefer it even if
                // it is shorter.
                let prefer_ocr = if browser && !uia.document_found {
                    !ocr_text.is_empty()
                } else {
                    ocr_text.chars().count() > text.trim().chars().count()
                };
                if prefer_ocr {
                    text = ocr_text;
                    source = TextSource::Ocr;
                }
            }
            ocr_ms = ocr_started.elapsed().as_millis() as u64;
        }
    }

    if text.trim().is_empty() && image.is_none() {
        return Err(ContextError::NoContent);
    }

    let redact_started = Instant::now();
    let (mut visible_text, mut redactions) = if options.redact {
        privacy::redact(&text)
    } else {
        (text, 0)
    };
    if visible_text.chars().count() > MAX_CHARS {
        visible_text = visible_text.chars().take(MAX_CHARS).collect();
    }

    let selection = uia.selection.map(|selection| {
        if options.redact {
            let (redacted, count) = privacy::redact(&selection);
            redactions += count;
            redacted
        } else {
            selection
        }
    });
    let redact_ms = redact_started.elapsed().as_millis() as u64;

    let encode_started = Instant::now();
    let thumb_jpeg = image
        .as_ref()
        .and_then(|image| capture::encode_jpeg(image, 320, 60));
    let encode_ms = encode_started.elapsed().as_millis() as u64;

    let (width, height) = image
        .as_ref()
        .map(|image| (image.width, image.height))
        .unwrap_or((info.width().max(0) as u32, info.height().max(0) as u32));

    let kept_image = if options.include_image { image } else { None };

    let context = ScreenContext {
        app: info.app,
        app_name: info.app_name,
        title: info.title,
        url: uia.url,
        selection,
        visible_text: visible_text.clone(),
        text_source: source,
        redactions,
        width,
        height,
        timings: Timings {
            info_ms,
            uia_ms,
            ocr_ms,
            capture_ms,
            redact_ms,
            encode_ms,
            total_ms: started.elapsed().as_millis() as u64,
            uia_nodes: uia.nodes,
            text_chars: visible_text.chars().count(),
            ocr_chars,
        },
    };

    Ok(ScreenCapture {
        context,
        image: kept_image,
        thumb_jpeg,
    })
}
