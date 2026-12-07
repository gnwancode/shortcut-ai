//! Clipboard content classification.
//!
//! The old detector counted regex hits with a threshold of two, which marked
//! indented prose as code and hid the text actions. This version requires a
//! structural signal (braces, indentation, tags, fence, shebang) or a strong
//! first-token keyword, and scores higher.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentType {
    Text,
    Code,
    Image,
}

impl ContentType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Code => "code",
            Self::Image => "image",
        }
    }
}

const STRONG_PREFIXES: &[&str] = &[
    "def ",
    "class ",
    "function ",
    "func ",
    "fn ",
    "import ",
    "const ",
    "let ",
    "var ",
    "val ",
    "public ",
    "private ",
    "protected ",
    "#include",
    "using ",
    "package ",
    "SELECT ",
    "INSERT ",
    "UPDATE ",
    "DELETE ",
    "CREATE ",
    "ALTER ",
    "DROP ",
    "npm ",
    "pnpm ",
    "yarn ",
    "pip ",
    "pip3 ",
    "git ",
    "docker ",
    "kubectl ",
    "curl ",
    "wget ",
    "chmod ",
    "chown ",
    "ssh ",
    "sudo ",
    "systemctl ",
];

const CONTROL_PREFIXES: &[&str] = &[
    "return ", "if ", "if(", "else", "elif ", "for ", "while ", "switch ", "case ", "try ", "try:",
    "catch ", "except ", "finally", "yield ", "await ", "break", "continue", "throw ", "new ",
];

const CALL_FRAGMENTS: &[&str] = &[
    "print(",
    "console.log(",
    "System.out.",
    "printf(",
    "fmt.",
    "println!(",
    "dbg!(",
];

const OPERATOR_FRAGMENTS: &[&str] = &["=>", "->", "::", "|>", "&&", "||"];

pub fn detect(content: &str, has_image: bool) -> ContentType {
    if has_image {
        return ContentType::Image;
    }
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return ContentType::Text;
    }

    // Valid JSON is code regardless of size.
    if ((trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']')))
        && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
    {
        return ContentType::Code;
    }

    let lines: Vec<&str> = trimmed.lines().collect();

    let fenced = trimmed.contains("```");
    let shebang = trimmed.starts_with("#!");
    let html_tag = trimmed.contains("</") || trimmed.contains("/>");

    let mut score = 0i32;
    if fenced {
        score += 3;
    }
    if shebang {
        score += 3;
    }
    if html_tag {
        score += 3;
    }

    let mut strong = 0;
    let mut control = 0;
    let mut assignments = 0;
    let mut call_lines = 0;
    let mut brace_lines = 0;
    let mut indented = 0;

    for (index, line) in lines.iter().enumerate() {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }

        if line.starts_with("  ") || line.starts_with('\t') {
            indented += 1;
        }

        if text.ends_with(';') || text.ends_with('{') || text.ends_with('}') {
            brace_lines += 1;
        }

        if is_strong_start(text) {
            strong += 1;
        }
        if CONTROL_PREFIXES
            .iter()
            .any(|prefix| text.starts_with(prefix))
        {
            control += 1;
        }
        if is_assignment(text) {
            assignments += 1;
        }
        if index < 40
            && CALL_FRAGMENTS
                .iter()
                .any(|fragment| text.contains(fragment))
        {
            call_lines += 1;
        }
    }

    if strong > 0 {
        score += 3;
    }
    if control >= 2 {
        score += 2;
    } else if control == 1 {
        score += 1;
    }
    if assignments >= 2 {
        score += 1;
    }
    if call_lines > 0 {
        score += 2;
    }
    if brace_lines >= 2 {
        score += 2;
    }
    if OPERATOR_FRAGMENTS.iter().any(|op| trimmed.contains(op)) {
        score += 1;
    }

    let structural = fenced
        || shebang
        || html_tag
        || brace_lines >= 2
        || (lines.len() >= 3 && indented * 10 >= lines.len() * 3);

    let indentation_signal = lines.len() >= 3 && indented * 10 >= lines.len() * 3;
    if indentation_signal {
        score += 2;
    }

    if score >= 3 && (structural || strong > 0) {
        ContentType::Code
    } else {
        ContentType::Text
    }
}

fn is_strong_start(text: &str) -> bool {
    // `from ... import ...` only, to avoid matching prose that starts with "from".
    if text.starts_with("from ") {
        return text.contains(" import ");
    }
    STRONG_PREFIXES
        .iter()
        .any(|prefix| text.starts_with(prefix))
}

fn is_assignment(text: &str) -> bool {
    if text.starts_with("//") || text.starts_with('#') || text.starts_with('*') {
        return false;
    }
    let Some(index) = text.find('=') else {
        return false;
    };
    let (before, after) = text.split_at(index);
    let after = &after[1..];

    if before.ends_with('=')
        || before.ends_with('!')
        || before.ends_with('<')
        || before.ends_with('>')
        || after.starts_with('=')
        || after.starts_with('>')
        || after.starts_with('~')
    {
        return false;
    }
    if after.trim().is_empty() {
        return false;
    }

    let name = before.trim();
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '[' | ']' | '$' | '"'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(input: &str) -> bool {
        detect(input, false) == ContentType::Code
    }

    #[test]
    fn python_function_is_code() {
        assert!(code("def hello():\n    print('world')\n    return True"));
    }

    #[test]
    fn javascript_block_is_code() {
        assert!(code("const x = 1;\nfunction foo() {\n  return x + 2;\n}"));
    }

    #[test]
    fn plain_sentence_is_text() {
        assert!(!code("Hello, this is plain text."));
    }

    #[test]
    fn indented_prose_is_text() {
        // Regression: the old detector returned "code" here.
        assert!(!code(
            "  Ini kutipan yang menjorok\n  dan baris kedua juga menjorok.\n  Selesai."
        ));
    }

    #[test]
    fn prose_with_punctuation_is_text() {
        assert!(!code(
            "Dia bilang (katanya) besok datang; tapi saya tidak yakin."
        ));
        assert!(!code(
            "Pertemuan diadakan pada hari Senin di ruang rapat lantai 3."
        ));
    }

    #[test]
    fn json_is_code() {
        assert!(code(
            "{\n  \"name\": \"Shortcut AI\",\n  \"version\": \"0.2.0\"\n}"
        ));
        assert!(code("[{\"a\": 1}, {\"a\": 2}]"));
    }

    #[test]
    fn sql_is_code() {
        assert!(code(
            "SELECT id, name, email FROM users WHERE status = 'active';"
        ));
    }

    #[test]
    fn single_cli_command_is_code() {
        assert!(code("npm install express"));
        assert!(code("git status"));
    }

    #[test]
    fn markdown_heading_is_text() {
        assert!(!code("# Judul\n\nIni paragraf biasa."));
    }

    #[test]
    fn html_is_code() {
        assert!(code("<div class=\"card\">hello</div>"));
    }

    #[test]
    fn image_wins() {
        assert_eq!(detect("whatever", true), ContentType::Image);
    }

    #[test]
    fn empty_is_text() {
        assert_eq!(detect("   ", false), ContentType::Text);
    }
}
