use crate::util::Side;
use anyhow::{bail, Result};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackSample {
    pub frames: Vec<String>,
    pub weight: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSample {
    pub symbol_ids: Vec<String>,
    pub frame_count: usize,
    pub weight: u64,
}

/// Parse folded eBPF stack lines (`frameA;frameB;frameC count`).
/// Identical frame sequences are aggregated; output is sorted by frame sequence.
pub fn parse_folded_profile(text: &str, side: Side) -> Result<Vec<StackSample>> {
    let mut aggregated: BTreeMap<Vec<String>, u64> = BTreeMap::new();

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(split_idx) = line.rfind(char::is_whitespace) else {
            bail!("{side} profile line {line_no}: expected '<frames> <count>', got '{line}'");
        };
        let frames_part = line[..split_idx].trim();
        let count_part = line[split_idx..].trim();
        let count: u64 = count_part.parse().map_err(|_| {
            anyhow::anyhow!("{side} profile line {line_no}: invalid sample count '{count_part}'")
        })?;
        if frames_part.is_empty() {
            bail!("{side} profile line {line_no}: stack has no frames");
        }
        let frames: Vec<String> = frames_part
            .split(';')
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(str::to_string)
            .collect();
        if frames.is_empty() {
            bail!("{side} profile line {line_no}: stack has no frames");
        }
        let entry = aggregated.entry(frames).or_insert(0);
        *entry = entry.saturating_add(count);
    }

    Ok(aggregated
        .into_iter()
        .map(|(frames, weight)| StackSample { frames, weight })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_comments_blank_lines_and_aggregates() {
        let text = "# eBPF folded profile\n\n  a;b;c 5\na;b;c 3\nx;y 2\n";
        let stacks = parse_folded_profile(text, Side::Base).unwrap();
        assert_eq!(stacks.len(), 2);
        let abc = stacks
            .iter()
            .find(|s| s.frames == vec!["a", "b", "c"])
            .unwrap();
        assert_eq!(abc.weight, 8);
        let xy = stacks.iter().find(|s| s.frames == vec!["x", "y"]).unwrap();
        assert_eq!(xy.weight, 2);
    }

    #[test]
    fn empty_and_comment_only_profiles_are_valid() {
        assert!(parse_folded_profile("", Side::Base).unwrap().is_empty());
        assert!(parse_folded_profile("# comment\n\n", Side::Target)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn rejects_missing_or_bad_count_with_side_and_line() {
        let err = parse_folded_profile("a;b 1\n# ok\na;b notanumber\n", Side::Base).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("base profile line 3"), "{msg}");
        assert!(msg.contains("invalid sample count"), "{msg}");

        let err = parse_folded_profile("a;b 1\na;b\n", Side::Target).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("target profile line 2"), "{msg}");

        let err = parse_folded_profile("a;b -1\n", Side::Base).unwrap_err();
        assert!(format!("{err:#}").contains("base profile line 1"));
    }

    #[test]
    fn empty_frames_are_rejected() {
        let err = parse_folded_profile(";; 2\n", Side::Base).unwrap_err();
        assert!(format!("{err:#}").contains("no frames"));
    }
}
