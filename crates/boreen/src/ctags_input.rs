use crate::util::Side;
use anyhow::{bail, Result};
use serde::de::IgnoredAny;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtagsTag {
    pub name: String,
    pub path: String,
    pub line: Option<u32>,
    pub kind: Option<String>,
    pub scope: Option<String>,
    pub signature: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged, bound(deserialize = "'de: 'a"))]
enum RawStr<'a> {
    Str(&'a str),
    Other(IgnoredAny),
}

impl RawStr<'_> {
    fn as_str(&self) -> Option<&str> {
        match self {
            RawStr::Str(value) => Some(*value),
            RawStr::Other(_) => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged, bound(deserialize = "'de: 'a"))]
enum RawKind<'a> {
    Str(&'a str),
    Num(serde_json::Number),
    Other(IgnoredAny),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawU64 {
    Num(u64),
    Other(IgnoredAny),
}

#[derive(Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
struct RawTag<'a> {
    #[serde(rename = "_type", default)]
    tag_type: Option<RawStr<'a>>,
    #[serde(default)]
    name: Option<RawStr<'a>>,
    #[serde(default)]
    path: Option<RawStr<'a>>,
    #[serde(default)]
    line: Option<RawU64>,
    #[serde(default)]
    kind: Option<RawKind<'a>>,
    #[serde(default)]
    scope: Option<RawStr<'a>>,
    #[serde(default)]
    signature: Option<RawStr<'a>>,
}

/// Parse Universal Ctags JSON output (one tag object per line).
/// Non-tag records (for example `_type: "ptag"`) are ignored.
pub fn parse_ctags_json(text: &str, side: Side) -> Result<Vec<CtagsTag>> {
    let mut tags = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if !line.starts_with('{') {
            match serde_json::from_str::<serde_json::Value>(line) {
                Ok(_) => bail!("{side} ctags line {line_no}: expected a JSON object"),
                Err(e) => bail!("{side} ctags line {line_no}: invalid JSON: {e}"),
            }
        }
        let tag: RawTag = serde_json::from_str(line)
            .map_err(|e| anyhow::anyhow!("{side} ctags line {line_no}: invalid JSON: {e}"))?;
        if let Some(tag_type) = tag.tag_type.as_ref().and_then(RawStr::as_str) {
            if tag_type != "tag" {
                continue;
            }
        }
        let name = tag
            .name
            .as_ref()
            .and_then(RawStr::as_str)
            .map(str::trim)
            .unwrap_or("");
        let path = tag
            .path
            .as_ref()
            .and_then(RawStr::as_str)
            .map(str::trim)
            .unwrap_or("");
        if name.is_empty() || path.is_empty() {
            continue;
        }
        let line = match tag.line {
            Some(RawU64::Num(n)) => u32::try_from(n).ok().filter(|n| *n > 0),
            _ => None,
        };
        let kind = match tag.kind.as_ref() {
            Some(RawKind::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Some(RawKind::Num(n)) => Some(n.to_string()),
            _ => None,
        };
        let scope = tag
            .scope
            .as_ref()
            .and_then(RawStr::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let signature = tag
            .signature
            .as_ref()
            .and_then(RawStr::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        tags.push(CtagsTag {
            name: name.to_string(),
            path: path.to_string(),
            line,
            kind,
            scope,
            signature,
        });
    }
    Ok(tags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tags_and_ignores_non_tags() {
        let text = r#"
{"_type": "ptag", "name": "TAG_FILE_FORMAT"}
{"_type": "tag", "name": "OrderService", "path": "src/api/orders/service.py", "line": 1, "kind": "class"}
{"_type": "tag", "name": "create_order", "path": "src/api/orders/service.py", "line": 4, "kind": "method", "scope": "OrderService", "signature": "(user)"}
{"name": "no_type", "path": "a.rs"}
"#;
        let tags = parse_ctags_json(text, Side::Base).unwrap();
        assert_eq!(tags.len(), 3);
        assert_eq!(tags[1].name, "create_order");
        assert_eq!(tags[1].scope.as_deref(), Some("OrderService"));
        assert_eq!(tags[1].signature.as_deref(), Some("(user)"));
        assert_eq!(tags[1].line, Some(4));
        assert_eq!(tags[2].name, "no_type");
        assert_eq!(tags[2].line, None);
    }

    #[test]
    fn malformed_json_names_side_and_line() {
        let text = "{\"name\":\"ok\",\"path\":\"a.rs\"}\nnot json\n";
        let err = parse_ctags_json(text, Side::Target).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("target ctags line 2"), "{msg}");
        assert!(msg.contains("invalid JSON"), "{msg}");
    }

    #[test]
    fn skips_entries_without_name_or_path() {
        let text = r#"
{"_type":"tag","name":"","path":"a.rs"}
{"_type":"tag","name":"x"}
{"_type":"tag","name":"y","path":"b.rs"}
"#;
        let tags = parse_ctags_json(text, Side::Base).unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "y");
    }
}
