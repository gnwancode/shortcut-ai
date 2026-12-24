//! Screen capture orchestration (UI Automation + GDI + Windows OCR).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use shortcut_context::capture::{encode_jpeg, CapturedImage};
use shortcut_context::{privacy, CaptureOptions, ContextError, ScreenCapture, WindowInfo};

use crate::events::{self, AppEvent};
use crate::platform;

const MAX_PENDING_UIA_THREADS: usize = 4;
static PENDING_UIA_THREADS: AtomicUsize = AtomicUsize::new(0);

struct PendingUiaGuard;

impl Drop for PendingUiaGuard {
    fn drop(&mut self) {
        PENDING_UIA_THREADS.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn spawn_capture(
    generation: u64,
    hwnd: isize,
    info: WindowInfo,
    settings: shortcut_core::config::Settings,
) {
    std::thread::spawn(move || {
        if privacy::is_denied(&info.app, &settings.screen_denylist) {
            events::send(AppEvent::ScreenDenied {
                generation,
                hwnd,
                app: info.app,
                app_name: info.app_name,
            });
            return;
        }

        let was_foreground = platform::foreground_window() == hwnd;
        platform::focus_window(hwnd);
        if !was_foreground {
            std::thread::sleep(Duration::from_millis(60));
        }
        let started = Instant::now();
        let mut uia = extract_with_timeout(hwnd, info.pid, 300, 900);
        if is_browser(&info.app) && !uia.document_found {
            std::thread::sleep(Duration::from_millis(120));
            let retry = extract_with_timeout(hwnd, info.pid, 300, 900);
            if retry.document_found {
                uia = retry;
            }
        }
        let uia_ms = started.elapsed().as_millis() as u64;

        // Make sure the target owns the foreground, our own windows have been
        // hidden by the UI thread, and DWM has finished composing before the
        // pixels are sampled from the screen.
        if platform::foreground_window() != hwnd {
            platform::focus_window(hwnd);
            std::thread::sleep(Duration::from_millis(60));
        }
        platform::flush_composition();
        std::thread::sleep(Duration::from_millis(40));

        let capture_started = Instant::now();
        let image = shortcut_context::capture::capture_window(
            hwnd,
            (info.left, info.top, info.right, info.bottom),
        );
        let capture_ms = capture_started.elapsed().as_millis() as u64;

        // Pixels are safely captured; the capsule may now appear in its
        // loading state while OCR/redaction finishes off the critical path.
        events::send(AppEvent::ScreenCaptured { generation });

        let options = CaptureOptions {
            include_image: true,
            ocr: true,
            force_ocr: false,
            redact: settings.redact_sensitive,
            denylist: settings.screen_denylist.clone(),
            uia_budget_ms: 300,
        };
        match shortcut_context::context::capture_window_prepared(
            hwnd, &options, uia, uia_ms, image, capture_ms,
        ) {
            Ok(capture) => events::send(AppEvent::ScreenReady {
                generation,
                hwnd,
                capture,
            }),
            Err(ContextError::Denied(app_name)) => events::send(AppEvent::ScreenDenied {
                generation,
                hwnd,
                app: info.app,
                app_name,
            }),
            Err(error) => events::send(AppEvent::ScreenError {
                generation,
                hwnd,
                message: error.to_string(),
            }),
        }
    });
}

fn is_browser(app: &str) -> bool {
    matches!(
        app.to_ascii_lowercase().as_str(),
        "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "arc.exe"
            | "vivaldi.exe"
    )
}

fn extract_with_timeout(
    hwnd: isize,
    pid: u32,
    budget_ms: u64,
    wait_ms: u64,
) -> shortcut_context::uia::UiaResult {
    let mut active = PENDING_UIA_THREADS.load(Ordering::SeqCst);
    loop {
        if active >= MAX_PENDING_UIA_THREADS {
            tracing::warn!("too many pending UIA extractions; falling back to OCR");
            return shortcut_context::uia::UiaResult::default();
        }
        match PENDING_UIA_THREADS.compare_exchange(
            active,
            active + 1,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => break,
            Err(current) => active = current,
        }
    }

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _guard = PendingUiaGuard;
        let result = shortcut_context::uia::extract(hwnd, pid, budget_ms);
        let _ = tx.send(result);
    });
    match rx.recv_timeout(Duration::from_millis(wait_ms)) {
        Ok(result) => result,
        Err(_) => {
            tracing::warn!(hwnd, wait_ms, "UIA timed out; falling back to OCR");
            shortcut_context::uia::UiaResult::default()
        }
    }
}

pub fn clean_copied_text(value: &str, title: &str) -> String {
    const CHROME: [&str; 18] = [
        "Status Bar",
        "Application",
        "Vertical",
        "Horizontal",
        "System",
        "Minimize",
        "Maximize",
        "Close",
        "File",
        "Edit",
        "Format",
        "View",
        "Help",
        "Line up",
        "Line down",
        "Windows (CRLF)",
        "UTF-8",
        "100%",
    ];
    let mut out = String::new();
    for line in value.lines() {
        let trimmed = line.trim();
        if trimmed == title || CHROME.contains(&trimmed) {
            continue;
        }
        if trimmed.starts_with("Ln ") && trimmed.contains(", Col ") {
            continue;
        }
        if trimmed.ends_with('%')
            && trimmed[..trimmed.len() - 1]
                .chars()
                .all(|ch| ch.is_ascii_digit())
        {
            continue;
        }
        if !trimmed.is_empty() || !out.is_empty() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

/// Copy the already-redacted screen text without calling a model.
pub fn copy_screen_text(capture: &ScreenCapture) -> Result<usize, String> {
    let mut text = clean_copied_text(&capture.context.visible_text, &capture.context.title);
    if text.chars().count() < 8 {
        if let Some(ocr) = capture
            .image
            .as_ref()
            .and_then(shortcut_context::ocr::recognize)
        {
            text = clean_copied_text(&ocr, &capture.context.title);
        }
    }
    let (text, _) = privacy::redact(&text);
    if text.trim().is_empty() {
        return Err("Tidak ada teks yang bisa disalin".to_string());
    }
    crate::clipboard::copy_text(&text)?;
    Ok(text.chars().count())
}

pub fn encode_full_jpeg(image: &CapturedImage) -> Option<String> {
    let jpeg = encode_jpeg(image, 1280, 80)?;
    Some(crate::clipboard::to_base64(&jpeg))
}

pub fn to_core_context(
    context: &shortcut_context::model::ScreenContext,
) -> shortcut_core::actions::ScreenContext {
    shortcut_core::actions::ScreenContext {
        app: context.app.clone(),
        app_name: context.app_name.clone(),
        title: context.title.clone(),
        url: context.url.clone(),
        selection: context.selection.clone(),
        visible_text: context.visible_text.clone(),
        text_source: context.text_source.as_str().to_string(),
        redactions: context.redactions,
        width: context.width,
        height: context.height,
    }
}

#[cfg(test)]
mod tests {
    use super::clean_copied_text;

    #[test]
    fn copies_document_without_window_chrome() {
        let text = "*Untitled - Notepad\nRencana rapat\nTim: Andi\nStatus Bar\nLn 4, Col 2\n100%\nWindows (CRLF)\nUTF-8\nFile\nEdit\nHelp";
        assert_eq!(
            clean_copied_text(text, "*Untitled - Notepad"),
            "Rencana rapat\nTim: Andi"
        );
    }
}
