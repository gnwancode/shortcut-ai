//! Default prompts and template resolution.
//!
//! Templates and the language map mirror the Python backend exactly so output
//! stays identical after the migration. Screen actions are new in v0.4 and are
//! only shown by the Context Capsule (`content_types: ["screen"]`).

use crate::config::CustomPrompt;
use crate::error::{Error, Result};

pub const LANGUAGES: [(&str, &str); 14] = [
    ("id", "Indonesia"),
    ("en", "Inggris (English)"),
    ("ja", "Jepang (Japanese)"),
    ("ko", "Korea (Korean)"),
    ("zh", "Mandarin (Chinese)"),
    ("ar", "Arab (Arabic)"),
    ("es", "Spanyol (Spanish)"),
    ("fr", "Prancis (French)"),
    ("de", "Jerman (German)"),
    ("pt", "Portugis (Portuguese)"),
    ("ru", "Rusia (Russian)"),
    ("th", "Thailand (Thai)"),
    ("vi", "Vietnam (Vietnamese)"),
    ("ms", "Melayu (Malay)"),
];

fn prompt(
    id: &str,
    name: &str,
    icon: &str,
    template: &str,
    description: &str,
    content_types: &[&str],
    needs_vision: bool,
) -> CustomPrompt {
    CustomPrompt {
        id: id.to_string(),
        name: name.to_string(),
        icon: icon.to_string(),
        prompt_template: template.to_string(),
        description: description.to_string(),
        content_types: content_types.iter().map(|kind| kind.to_string()).collect(),
        needs_vision,
    }
}

/// Clipboard actions available in the text/selection popup.
pub fn base_prompts() -> Vec<CustomPrompt> {
    vec![
        prompt(
            "translate",
            "Terjemahkan",
            "🌐",
            "Terjemahkan teks berikut ke bahasa {target_lang}. Berikan HANYA hasil terjemahan, tanpa penjelasan tambahan.\n\nTeks:\n{content}",
            "Terjemahkan teks ke bahasa lain",
            &["text"],
            false,
        ),
        prompt(
            "explain",
            "Jelaskan",
            "📖",
            "Jelaskan teks berikut dengan bahasa yang sederhana dan mudah dipahami, seperti menjelaskan ke anak berusia 10 tahun. Gunakan bahasa Indonesia.\n\nTeks:\n{content}",
            "Jelaskan teks dengan sederhana",
            &["text"],
            false,
        ),
        prompt(
            "summarize",
            "Ringkas",
            "📝",
            "Buat ringkasan singkat dan padat dari teks berikut dalam bahasa Indonesia. Fokus pada poin-poin utama.\n\nTeks:\n{content}",
            "Buat ringkasan singkat",
            &["text"],
            false,
        ),
        prompt(
            "fix_writing",
            "Perbaiki Tulisan",
            "✍️",
            "Perbaiki tata bahasa, ejaan, dan gaya penulisan dari teks berikut agar lebih profesional dan rapi. Berikan HANYA hasil perbaikan.\n\nTeks:\n{content}",
            "Perbaiki tata bahasa dan buat lebih profesional",
            &["text"],
            false,
        ),
        prompt(
            "explain_code",
            "Jelaskan Kode",
            "🐛",
            "Jelaskan kode berikut dengan bahasa Indonesia yang mudah dipahami. Jelaskan apa yang dilakukan setiap bagian penting.\n\nKode:\n```\n{content}\n```",
            "Jelaskan apa yang dilakukan kode",
            &["code"],
            false,
        ),
        prompt(
            "review_code",
            "Review Kode",
            "🔍",
            "Review kode berikut. Identifikasi bug potensial, masalah keamanan, dan berikan saran perbaikan. Gunakan bahasa Indonesia.\n\nKode:\n```\n{content}\n```",
            "Temukan bug dan saran perbaikan",
            &["code"],
            false,
        ),
        prompt(
            "describe_image",
            "Jelaskan Gambar",
            "🖼️",
            "Deskripsikan gambar ini dengan detail dalam bahasa Indonesia. Jelaskan apa yang terlihat, konteks, dan informasi penting lainnya.",
            "Deskripsikan isi gambar",
            &["image"],
            true,
        ),
        prompt(
            "ocr",
            "Ekstrak Teks (OCR)",
            "📄",
            "Ekstrak semua teks yang terlihat dalam gambar ini. Berikan HANYA teks yang ditemukan, tanpa penjelasan tambahan. Pertahankan format asli sebisa mungkin.",
            "Ambil teks dari gambar",
            &["image"],
            true,
        ),
        prompt(
            "ask_ai",
            "Tanya AI",
            "💬",
            "{user_prompt}\n\nKonteks:\n{content}",
            "Tanya AI dengan pertanyaan bebas",
            &["text", "code", "image"],
            false,
        ),
    ]
}

/// Screen actions shown by the Context Capsule.
pub fn screen_prompts() -> Vec<CustomPrompt> {
    vec![
        prompt(
            "screen_explain",
            "Jelaskan Layar",
            "🖥️",
            "Jelaskan apa yang sedang saya kerjakan di layar ini. Sebutkan aplikasi, konteks, dan hal penting yang terlihat. Gunakan bahasa Indonesia yang ringkas.\n\n{content}",
            "Pahami apa yang sedang dikerjakan",
            &["screen"],
            false,
        ),
        prompt(
            "screen_summarize",
            "Ringkas Layar",
            "📝",
            "Ringkas isi layar ini ke poin-poin utama. Gunakan bahasa Indonesia.\n\n{content}",
            "Ringkas isi layar",
            &["screen"],
            false,
        ),
        prompt(
            "screen_troubleshoot",
            "Cari Masalah",
            "🛠️",
            "Identifikasi error, masalah, atau hal yang salah di layar ini, lalu jelaskan solusinya. Gunakan bahasa Indonesia.\n\n{content}",
            "Cari error dan solusinya",
            &["screen"],
            false,
        ),
        prompt(
            "screen_next",
            "Saran Tindakan",
            "➡️",
            "Berdasarkan layar ini, apa langkah berikutnya yang sebaiknya saya lakukan? Berikan langkah konkret. Gunakan bahasa Indonesia.\n\n{content}",
            "Saran langkah selanjutnya",
            &["screen"],
            false,
        ),
        prompt(
            "screen_reply",
            "Buat Balasan",
            "💬",
            "Buat balasan yang sesuai untuk konteks di layar ini. Gunakan bahasa Indonesia yang natural.\n\n{content}",
            "Draf balasan untuk konteks ini",
            &["screen"],
            false,
        ),
        prompt(
            "screen_translate",
            "Terjemahkan Layar",
            "🌐",
            "Terjemahkan teks yang terlihat di layar ini ke bahasa {target_lang}. Berikan HANYA hasil terjemahan, tanpa penjelasan tambahan.\n\n{content}",
            "Terjemahkan isi layar",
            &["screen"],
            false,
        ),
        prompt(
            "screen_ui_review",
            "Review Tampilan",
            "🎨",
            "Review tampilan UI ini secara visual: layout, hierarki, kontras, dan elemen yang bisa diperbaiki. Gunakan bahasa Indonesia.\n\n{content}",
            "Review visual UI di layar",
            &["screen"],
            true,
        ),
        prompt(
            "screen_ask",
            "Tanya Layar",
            "❓",
            "{user_prompt}\n\nKonteks layar:\n{content}",
            "Tanya apa saja tentang layar",
            &["screen"],
            false,
        ),
    ]
}

pub fn default_prompts() -> Vec<CustomPrompt> {
    let mut prompts = base_prompts();
    prompts.extend(screen_prompts());
    prompts
}

pub fn language_name(code: &str) -> String {
    LANGUAGES
        .iter()
        .find(|(key, _)| *key == code)
        .map(|(_, name)| (*name).to_string())
        .unwrap_or_else(|| code.to_string())
}

/// Turn a prompt template into the final provider prompt.
pub fn resolve(
    prompts: &[CustomPrompt],
    action_id: &str,
    content: &str,
    target_lang: Option<&str>,
    user_prompt: Option<&str>,
    default_language: &str,
) -> Result<String> {
    let prompt = prompts
        .iter()
        .find(|prompt| prompt.id == action_id)
        .ok_or_else(|| Error::msg(format!("Unknown action: {action_id}")))?;

    let language = language_name(target_lang.unwrap_or(default_language));

    let template = if action_id == "ask_ai" && content.trim().is_empty() {
        "{user_prompt}".to_string()
    } else {
        prompt.prompt_template.replace("{content}", content)
    };

    let resolved = template
        .replace("{target_lang}", &language)
        .replace("{user_prompt}", user_prompt.unwrap_or(""));

    Ok(resolved.trim().to_string())
}

pub fn has_target_lang(prompt: &CustomPrompt) -> bool {
    prompt.prompt_template.contains("{target_lang}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompts() -> Vec<CustomPrompt> {
        base_prompts()
    }

    #[test]
    fn translate_resolves_language_and_content() {
        let out = resolve(
            &prompts(),
            "translate",
            "Hello world",
            Some("id"),
            None,
            "id",
        )
        .unwrap();
        assert!(out.contains("Hello world"));
        assert!(out.contains("Indonesia"));
        assert!(!out.contains("{target_lang}"));
    }

    #[test]
    fn ask_ai_without_context_uses_only_prompt() {
        let out = resolve(
            &prompts(),
            "ask_ai",
            "   ",
            None,
            Some("Explain gravity"),
            "id",
        )
        .unwrap();
        assert_eq!(out, "Explain gravity");
    }

    #[test]
    fn ask_ai_with_context_keeps_both() {
        let out = resolve(
            &prompts(),
            "ask_ai",
            "code here",
            None,
            Some("What is this?"),
            "id",
        )
        .unwrap();
        assert!(out.contains("What is this?"));
        assert!(out.contains("code here"));
    }

    #[test]
    fn unknown_action_fails() {
        let err = resolve(&prompts(), "nope", "x", None, None, "id").unwrap_err();
        assert!(err.to_string().contains("Unknown action"));
    }

    #[test]
    fn fallback_language_code_is_used_verbatim() {
        let out = resolve(&prompts(), "translate", "x", Some("xx"), None, "id").unwrap();
        assert!(out.contains("xx"));
    }

    #[test]
    fn only_translate_declares_target_lang() {
        let defaults = prompts();
        let translate = defaults.iter().find(|p| p.id == "translate").unwrap();
        assert!(has_target_lang(translate));
        let explain = defaults.iter().find(|p| p.id == "explain").unwrap();
        assert!(!has_target_lang(explain));
    }

    #[test]
    fn screen_actions_use_the_screen_content_type() {
        let screen = screen_prompts();
        assert_eq!(screen.len(), 8);
        assert!(screen
            .iter()
            .all(|prompt| prompt.content_types == vec!["screen".to_string()]));
        assert!(
            screen
                .iter()
                .find(|prompt| prompt.id == "screen_ui_review")
                .unwrap()
                .needs_vision
        );
    }

    #[test]
    fn screen_translate_uses_target_language() {
        let out = resolve(
            &screen_prompts(),
            "screen_translate",
            "Hello world",
            Some("en"),
            None,
            "id",
        )
        .unwrap();
        assert!(out.contains("Hello world"));
        assert!(out.contains("Inggris"));
        assert!(!out.contains("{target_lang}"));
    }

    #[test]
    fn screen_prompt_includes_screen_text() {
        let prompts = default_prompts();
        let out = resolve(
            &prompts,
            "screen_explain",
            "Aplikasi: Chrome\nTeks layar: error 500",
            None,
            None,
            "id",
        )
        .unwrap();
        assert!(out.contains("error 500"));
        assert!(out.contains("Jelaskan"));
    }
}
