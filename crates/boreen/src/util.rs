use std::borrow::Cow;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    Base,
    Target,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Base => "base",
            Side::Target => "target",
        }
    }
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Escape JSON so it can be embedded inside an HTML `<script>` element safely.
pub fn escape_json_for_script(json: &str) -> String {
    let bytes = json.as_bytes();
    let mut out = String::with_capacity(json.len());
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let (replacement, width) = match bytes[i] {
            b'&' => ("\\u0026", 1),
            b'<' => ("\\u003c", 1),
            b'>' => ("\\u003e", 1),
            0xE2 if i + 2 < bytes.len() && bytes[i + 1] == 0x80 && bytes[i + 2] == 0xA8 => {
                ("\\u2028", 3)
            }
            0xE2 if i + 2 < bytes.len() && bytes[i + 1] == 0x80 && bytes[i + 2] == 0xA9 => {
                ("\\u2029", 3)
            }
            _ => {
                i += 1;
                continue;
            }
        };
        out.push_str(&json[start..i]);
        out.push_str(replacement);
        i += width;
        start = i;
    }
    out.push_str(&json[start..]);
    out
}

pub fn normalize_path(path: &str) -> String {
    let replaced;
    let mut s = if path.contains('\\') {
        replaced = path.replace('\\', "/");
        replaced.as_str()
    } else {
        path
    };
    while let Some(rest) = s.strip_prefix("./") {
        s = rest;
    }
    s.trim_start_matches('/').to_string()
}

/// Normalize a source path supplied by a profiler adapter. Non-file URL
/// schemes and empty values become `None`.
pub fn clean_adapter_file(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let rest = if let Some(rest) = trimmed.strip_prefix("file://") {
        rest
    } else if trimmed.contains("://")
        || trimmed.starts_with("node:")
        || trimmed.starts_with("webpack:")
    {
        return None;
    } else {
        trimmed
    };
    let path = match rest.find(['?', '#']) {
        Some(idx) => &rest[..idx],
        None => rest,
    };
    let replaced;
    let normalized = if path.contains('\\') {
        replaced = path.replace('\\', "/");
        replaced.as_str()
    } else {
        path
    };
    let decoded: Cow<'_, str> = if normalized.contains('%') {
        Cow::Owned(percent_decode(normalized))
    } else {
        Cow::Borrowed(normalized)
    };
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_value(bytes[i + 1]), hex_value(bytes[i + 2])) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Replace ID-hostile characters with `_` and collapse surrounding whitespace.
pub fn sanitize_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.trim().chars() {
        if ch.is_whitespace() || matches!(ch, ':' | '/' | '\\') {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        return "unknown".to_string();
    }
    if trimmed.len() == out.len() {
        return out;
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_script_breaking_json() {
        let escaped = escape_json_for_script(r#"{"x":"</script>&"}"#);
        assert!(!escaped.contains("</script>"));
        assert!(escaped.contains("\\u003c/script\\u003e"));
        assert!(escaped.contains("\\u0026"));
    }

    #[test]
    fn normalizes_and_sanitizes() {
        assert_eq!(normalize_path("./src\\api/orders.py"), "src/api/orders.py");
        assert_eq!(normalize_path("/abs/path.rs"), "abs/path.rs");
        assert_eq!(sanitize_segment("Order Service"), "Order_Service");
        assert_eq!(sanitize_segment("a:b/c"), "a_b_c");
        assert_eq!(sanitize_segment("  "), "unknown");
    }
}
