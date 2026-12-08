//! Privacy filters: app denylist and secret redaction.
//!
//! Redaction runs before the context is stored or sent to a model. It is
//! intentionally conservative: API keys, bearer tokens, emails and
//! Luhn-valid card numbers are replaced, while ordinary text is untouched.

use std::sync::OnceLock;

use regex::{Captures, Regex};

pub const DEFAULT_DENYLIST: &[&str] = &[
    "keepass.exe",
    "keepassxc.exe",
    "1password.exe",
    "bitwarden.exe",
    "lastpass.exe",
    "dashlane.exe",
    "enpass.exe",
    "roboform.exe",
    "logonui.exe",
    "lockapp.exe",
    "credentialui.exe",
    "consent.exe",
    "mstsc.exe",
];

pub fn is_denied(app: &str, extra: &[String]) -> bool {
    let app = normalize_app(app);
    if app.is_empty() {
        return true;
    }
    DEFAULT_DENYLIST
        .iter()
        .copied()
        .chain(extra.iter().map(String::as_str))
        .map(normalize_app)
        .any(|denied| !denied.is_empty() && denied == app)
}

fn normalize_app(app: &str) -> String {
    app.trim()
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_ascii_lowercase()
}

fn patterns() -> &'static [(Regex, &'static str)] {
    static PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        vec![
            (
                Regex::new(
                    r"(?i)\b(?:sk-[a-z0-9_-]{16,}|gh[pousr]_[a-z0-9]{20,}|github_pat_[a-z0-9_]{22,}|eyJ[a-z0-9_-]{8,}\.[a-z0-9_-]{8,}\.[a-z0-9_-]{5,}|xox[baprs]-[a-z0-9-]{10,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{20,})\b",
                )
                .expect("api key regex"),
                "[REDACTED_KEY]",
            ),
            (
                Regex::new(r"(?i)\b(bearer\s+)[a-z0-9._\-]{20,}\b").expect("bearer regex"),
                "Bearer [REDACTED]",
            ),
            // Must run before the email rule, which would eat `password@host`.
            (
                Regex::new(r"(?i)\b([a-z][a-z0-9+.-]*://[^\s:/@]*:)[^\s/@]+@")
                    .expect("url credential regex"),
                "${1}[REDACTED]@",
            ),
            (
                Regex::new(r"(?i)\b[\w.+-]+@[\w-]+\.[\w.-]+\b").expect("email regex"),
                "[EMAIL]",
            ),
            (
                Regex::new(r#"(?i)((?:password|passwd|secret|token|api[_-]?key)(?:[_-](?:access[_-]?)?key)?["']?\s*[:=]\s*)(?:"[^"\n]*"|'[^'\n]*'|[^\s,;]+)"#)
                    .expect("secret assignment regex"),
                "${1}[REDACTED]",
            ),
        ]
    })
}

fn card_pattern() -> &'static Regex {
    static CARD: OnceLock<Regex> = OnceLock::new();
    CARD.get_or_init(|| Regex::new(r"\b(?:\d[ -]?){13,19}\b").expect("card regex"))
}

pub fn redact(text: &str) -> (String, usize) {
    if text.is_empty() {
        return (String::new(), 0);
    }

    let mut output = text.to_string();
    let mut count = 0usize;

    for (pattern, replacement) in patterns() {
        let matches = pattern.find_iter(&output).count();
        if matches > 0 {
            output = pattern.replace_all(&output, *replacement).into_owned();
            count += matches;
        }
    }

    // Card numbers: only redact when the digits pass the Luhn checksum, so
    // ordinary long numbers (timestamps, IDs) survive.
    let mut cards = 0usize;
    let redacted = card_pattern().replace_all(&output, |caps: &Captures| {
        let digits: String = caps
            .get(0)
            .map(|m| m.as_str())
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        if digits.len() >= 13 && luhn(&digits) {
            cards += 1;
            "[CARD]".to_string()
        } else {
            caps.get(0)
                .map(|m| m.as_str())
                .unwrap_or_default()
                .to_string()
        }
    });
    count += cards;

    (redacted.into_owned(), count)
}

fn luhn(digits: &str) -> bool {
    let mut sum = 0u32;
    let mut double = false;
    for byte in digits.bytes().rev() {
        let Some(mut value) = (byte as char).to_digit(10) else {
            return false;
        };
        if double {
            value *= 2;
            if value > 9 {
                value -= 9;
            }
        }
        sum += value;
        double = !double;
    }
    sum.is_multiple_of(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_and_email_are_redacted() {
        let (text, count) = redact("key=sk-1234567890abcdefghij email: user@example.com");
        assert!(text.contains("[REDACTED_KEY]"));
        assert!(text.contains("[EMAIL]"));
        assert_eq!(count, 2);
    }

    #[test]
    fn common_secret_shapes_are_redacted() {
        for input in [
            "DB_PASSWORD=hunter2abc",
            r#""password": "hunter2abc""#,
            "AWS_SECRET_ACCESS_KEY=hunter2abc",
            "github_pat_11ABCDEFG0hunter2abc_klmnopqrstuvwxyz",
            "postgres://admin:hunter2abc@db:5432/x",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.hunter2abc",
        ] {
            let (text, count) = redact(input);
            assert!(!text.contains("hunter2abc"), "leaked: {text}");
            assert!(count > 0);
        }
        assert_eq!(redact("max_tokens: 100").1, 0);
    }

    #[test]
    fn luhn_cards_only() {
        let (text, count) = redact("card 4111 1111 1111 1111 and number 1234 5678 9012 3456");
        assert!(text.contains("[CARD]"));
        assert!(text.contains("1234 5678 9012 3456"));
        assert_eq!(count, 1);
    }

    #[test]
    fn denylist_matches_with_and_without_extension() {
        let extra = vec!["MyBank".to_string()];
        assert!(is_denied("1Password.exe", &[]));
        assert!(is_denied("mybank.exe", &extra));
        assert!(!is_denied("chrome.exe", &extra));
    }

    #[test]
    fn ordinary_text_is_untouched() {
        let (text, count) = redact("Halo, ini teks biasa tanpa rahasia.");
        assert_eq!(count, 0);
        assert_eq!(text, "Halo, ini teks biasa tanpa rahasia.");
    }
}
