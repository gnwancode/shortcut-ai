//! Incremental line reader + Server-Sent Events helpers.
//!
//! Providers send different payload shapes (SSE JSON, NDJSON) but all are
//! newline delimited, so a single byte-level splitter covers every case. Bytes
//! are kept as bytes until a full line is available, which makes multi-byte
//! UTF-8 safe across chunk boundaries.

#[derive(Default)]
pub struct LineBuffer {
    buffer: Vec<u8>,
}

impl LineBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buffer.extend_from_slice(chunk);
        let mut lines = Vec::new();
        let mut start = 0usize;

        for index in 0..self.buffer.len() {
            if self.buffer[index] == b'\n' {
                let mut end = index;
                if end > start && self.buffer[end - 1] == b'\r' {
                    end -= 1;
                }
                lines.push(String::from_utf8_lossy(&self.buffer[start..end]).into_owned());
                start = index + 1;
            }
        }

        if start > 0 {
            self.buffer.drain(..start);
        }
        lines
    }

    pub fn finish(&mut self) -> Option<String> {
        if self.buffer.is_empty() {
            return None;
        }
        let line = String::from_utf8_lossy(&self.buffer).into_owned();
        self.buffer.clear();
        Some(line)
    }
}

/// Returns the payload of an SSE `data:` line, or `None` for comments,
/// `event:` lines and blank separators.
pub fn sse_data(line: &str) -> Option<&str> {
    let line = line.trim_end();
    if line.is_empty() || line.starts_with(':') {
        return None;
    }
    let payload = line.strip_prefix("data:")?;
    Some(payload.strip_prefix(' ').unwrap_or(payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_across_chunks() {
        let mut buffer = LineBuffer::new();
        assert!(buffer.push(b"data: {\"a\"").is_empty());
        let lines = buffer.push(b":1}\n\ndata: [DONE]\n");
        assert_eq!(lines, vec!["data: {\"a\":1}", "", "data: [DONE]"]);
    }

    #[test]
    fn handles_crlf() {
        let mut buffer = LineBuffer::new();
        let lines = buffer.push(b"event: x\r\ndata: hi\r\n");
        assert_eq!(lines, vec!["event: x", "data: hi"]);
    }

    #[test]
    fn keeps_multibyte_utf8_intact() {
        let mut buffer = LineBuffer::new();
        let text = "data: héllo ✓\n";
        let bytes = text.as_bytes();
        let (a, b) = bytes.split_at(8); // cut inside a multi-byte char
        assert!(buffer.push(a).is_empty());
        let lines = buffer.push(b);
        assert_eq!(lines, vec!["data: héllo ✓"]);
    }

    #[test]
    fn finishes_trailing_line() {
        let mut buffer = LineBuffer::new();
        buffer.push(b"no newline");
        assert_eq!(buffer.finish().as_deref(), Some("no newline"));
        assert_eq!(buffer.finish(), None);
    }

    #[test]
    fn sse_data_rules() {
        assert_eq!(sse_data("data: {\"x\":1}"), Some("{\"x\":1}"));
        assert_eq!(sse_data("data:{\"x\":1}"), Some("{\"x\":1}"));
        assert_eq!(sse_data(": OPENROUTER PROCESSING"), None);
        assert_eq!(sse_data("event: message_start"), None);
        assert_eq!(sse_data(""), None);
    }
}
