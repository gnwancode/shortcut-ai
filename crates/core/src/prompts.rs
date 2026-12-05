//! Default prompts and template resolution.
//!
//! Templates and the language map mirror the Python backend exactly so output
//! stays identical after the migration.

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

pub fn default_prompts() -> Vec<CustomPrompt> {
    vec![
        CustomPrompt {
            id: "translate".into(),
            name: "Terjemahkan".into(),
            icon: "🌐".into(),
            prompt_template: "Terjemahkan teks berikut ke bahasa {target_lang}. Berikan HANYA hasil terjemahan, tanpa penjelasan tambahan.\n\nTeks:\n{content}".into(),
            description: "Terjemahkan teks ke bahasa lain".into(),
            content_types: vec!["text".into()],
        },
        CustomPrompt {
            id: "explain".into(),
            name: "Jelaskan".into(),
            icon: "📖".into(),
            prompt_template: "Jelaskan teks berikut dengan bahasa yang sederhana dan mudah dipahami, seperti menjelaskan ke anak berusia 10 tahun. Gunakan bahasa Indonesia.\n\nTeks:\n{content}".into(),
            description: "Jelaskan teks dengan sederhana".into(),
            content_types: vec!["text".into()],
        },
        CustomPrompt {
            id: "summarize".into(),
            name: "Ringkas".into(),
            icon: "📝".into(),
            prompt_template: "Buat ringkasan singkat dan padat dari teks berikut dalam bahasa Indonesia. Fokus pada poin-poin utama.\n\nTeks:\n{content}".into(),
            description: "Buat ringkasan singkat".into(),
            content_types: vec!["text".into()],
        },
        CustomPrompt {
            id: "fix_writing".into(),
            name: "Perbaiki Tulisan".into(),
            icon: "✍️".into(),
            prompt_template: "Perbaiki tata bahasa, ejaan, dan gaya penulisan dari teks berikut agar lebih profesional dan rapi. Berikan HANYA hasil perbaikan.\n\nTeks:\n{content}".into(),
            description: "Perbaiki grammar & profesional-kan".into(),
            content_types: vec!["text".into()],
        },
        CustomPrompt {
            id: "explain_code".into(),
            name: "Jelaskan Kode".into(),
            icon: "🐛".into(),
            prompt_template: "Jelaskan kode berikut dengan bahasa Indonesia yang mudah dipahami. Jelaskan apa yang dilakukan setiap bagian penting.\n\nKode:\n```\n{content}\n```".into(),
            description: "Jelaskan apa yang dilakukan kode".into(),
            content_types: vec!["code".into()],
        },
        CustomPrompt {
            id: "review_code".into(),
            name: "Review Kode".into(),
            icon: "🔍".into(),
            prompt_template: "Review kode berikut. Identifikasi bug potensial, masalah keamanan, dan berikan saran perbaikan. Gunakan bahasa Indonesia.\n\nKode:\n```\n{content}\n```".into(),
            description: "Temukan bug dan saran perbaikan".into(),
            content_types: vec!["code".into()],
        },
        CustomPrompt {
            id: "describe_image".into(),
            name: "Jelaskan Gambar".into(),
            icon: "🖼️".into(),
            prompt_template: "Deskripsikan gambar ini dengan detail dalam bahasa Indonesia. Jelaskan apa yang terlihat, konteks, dan informasi penting lainnya.".into(),
            description: "Deskripsikan isi gambar".into(),
            content_types: vec!["image".into()],
        },
        CustomPrompt {
            id: "ocr".into(),
            name: "Ekstrak Teks (OCR)".into(),
            icon: "📄".into(),
            prompt_template: "Ekstrak semua teks yang terlihat dalam gambar ini. Berikan HANYA teks yang ditemukan, tanpa penjelasan tambahan. Pertahankan format asli sebisa mungkin.".into(),
            description: "Ambil teks dari gambar".into(),
            content_types: vec!["image".into()],
        },
        CustomPrompt {
            id: "ask_ai".into(),
            name: "Tanya AI".into(),
            icon: "💬".into(),
            prompt_template: "{user_prompt}\n\nKonteks:\n{content}".into(),
            description: "Tanya AI dengan prompt bebas".into(),
            content_types: vec!["text".into(), "code".into(), "image".into()],
        },
    ]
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
        default_prompts()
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
}
