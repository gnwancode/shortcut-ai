//! Windows UI Automation extraction.
//!
//! UI Automation gives us structured text (names, values, document ranges)
//! without OCR. It works well for Win32, UWP, WPF and most browsers; Electron
//! apps expose a limited tree, which is why the caller falls back to OCR.

use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

use uiautomation::patterns::{UITextPattern, UIValuePattern};
use uiautomation::types::{ControlType, Handle};
use uiautomation::{UIAutomation, UIElement, UITreeWalker};

const MAX_NODES: usize = 500;
const MAX_CHARS: usize = 16_000;

#[derive(Debug, Clone, Default)]
pub struct UiaResult {
    pub text: String,
    pub selection: Option<String>,
    pub url: Option<String>,
    pub nodes: usize,
    pub document_found: bool,
}

pub fn extract(hwnd: isize, pid: u32, budget_ms: u64) -> UiaResult {
    let Ok(automation) = UIAutomation::new() else {
        return UiaResult::default();
    };
    let Ok(root) = automation.element_from_handle(Handle::from(hwnd)) else {
        return UiaResult::default();
    };
    let Ok(walker) = automation.get_control_view_walker() else {
        return UiaResult::default();
    };

    let selection = focused_selection(&automation, pid);
    let deadline = Instant::now() + Duration::from_millis(budget_ms.max(50));

    let mut queue: VecDeque<UIElement> = VecDeque::new();
    queue.push_back(root);

    let mut nodes = 0usize;
    let mut labels: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut document_text: Option<String> = None;
    let mut document_found = false;
    let mut url: Option<String> = None;

    while let Some(element) = queue.pop_front() {
        if Instant::now() >= deadline || nodes >= MAX_NODES {
            break;
        }
        nodes += 1;

        if element.is_offscreen().unwrap_or(false) {
            continue;
        }
        if element.is_password().unwrap_or(false) {
            continue;
        }

        let control = element.get_control_type().ok();
        let name = element.get_name().unwrap_or_default();
        let mut value = String::new();

        if matches!(
            control,
            Some(ControlType::Edit) | Some(ControlType::Document)
        ) {
            if let Ok(pattern) = element.get_pattern::<UIValuePattern>() {
                value = pattern.get_value().unwrap_or_default();
            }
        }

        // Browser address bar / URL fields.
        if matches!(control, Some(ControlType::Edit)) {
            let candidate = if !value.trim().is_empty() {
                value.trim()
            } else {
                name.trim()
            };
            if candidate.starts_with("http://")
                || candidate.starts_with("https://")
                || candidate.starts_with("file://")
            {
                url = Some(candidate.to_string());
            }
        }

        if matches!(control, Some(ControlType::Document)) {
            document_found = true;
        }

        // Document/editor text: use TextPattern and do not descend into the
        // subtree (it would duplicate every line).
        let mut used_range = false;
        if matches!(
            control,
            Some(ControlType::Document) | Some(ControlType::Edit)
        ) {
            if let Ok(pattern) = element.get_pattern::<UITextPattern>() {
                if let Ok(range) = pattern.get_document_range() {
                    if let Ok(text) = range.get_text(MAX_CHARS as i32) {
                        let normalized = normalize(&text);
                        if normalized.chars().count() >= 80 {
                            if document_text.is_none()
                                || matches!(control, Some(ControlType::Document))
                            {
                                document_text = Some(normalized);
                            }
                            used_range = true;
                        }
                    }
                }
            }
        }

        if !used_range {
            let candidate = if !value.trim().is_empty() {
                value.trim()
            } else {
                name.trim()
            };
            if candidate.chars().count() >= 2 && seen.insert(candidate.to_string()) {
                labels.push(candidate.to_string());
            }

            if let Ok(child) = walker.get_first_child(&element) {
                enqueue_siblings(&walker, child, &mut queue);
            }
        }
    }

    let text = match document_text {
        Some(text) => truncate(&text, MAX_CHARS),
        None => truncate(&labels.join("\n"), MAX_CHARS),
    };

    UiaResult {
        text,
        selection,
        url,
        nodes,
        document_found,
    }
}

fn enqueue_siblings(walker: &UITreeWalker, first: UIElement, queue: &mut VecDeque<UIElement>) {
    let mut current = first;
    loop {
        queue.push_back(current.clone());
        match walker.get_next_sibling(&current) {
            Ok(next) => current = next,
            Err(_) => break,
        }
    }
}

fn focused_selection(automation: &UIAutomation, pid: u32) -> Option<String> {
    let focused = automation.get_focused_element().ok()?;
    if focused.get_process_id().ok()? != pid {
        return None;
    }
    let pattern = focused.get_pattern::<UITextPattern>().ok()?;
    let ranges = pattern.get_selection().ok()?;

    let mut parts = Vec::new();
    for range in ranges {
        if let Ok(text) = range.get_text(4000) {
            let text = text.trim();
            if !text.is_empty() {
                parts.push(text.to_string());
            }
        }
    }

    if parts.is_empty() {
        None
    } else {
        Some(truncate(&parts.join("\n"), 8_000))
    }
}

fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.replace('\r', "").lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    value.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_collapses_extra_blank_lines() {
        assert_eq!(normalize("a\r\n\r\n\r\nb  \n"), "a\n\nb");
    }

    #[test]
    fn truncation_is_char_safe() {
        assert_eq!(truncate("héllo", 3), "hél");
    }
}
