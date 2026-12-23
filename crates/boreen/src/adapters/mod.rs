pub mod cpuprofile;
pub mod folded;
pub mod jfr_json;
pub mod perf_script;
pub mod pprof;
pub mod speedscope;

use crate::util::{clean_adapter_file, Side};
use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

type FrameIdentity = (String, Option<String>, Option<String>, Option<String>);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Frame {
    pub name: String,
    pub qualified_name: Option<String>,
    pub scope: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub kind: Option<String>,
    pub signature: Option<String>,
    pub is_test: Option<bool>,
}

impl Frame {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            qualified_name: None,
            scope: None,
            file: None,
            line: None,
            kind: None,
            signature: None,
            is_test: None,
        }
    }

    pub fn with_file(mut self, raw: Option<&str>) -> Self {
        self.file = raw.and_then(clean_adapter_file);
        self
    }

    pub fn identity(&self) -> FrameIdentity {
        (
            self.name.clone(),
            self.qualified_name.clone(),
            self.scope.clone(),
            self.file.clone(),
        )
    }

    pub fn needs_ctags(&self) -> bool {
        self.file.is_none() && self.scope.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureSample {
    pub frames: Vec<Frame>,
    pub weight: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub format: &'static str,
    pub samples: Vec<CaptureSample>,
}

impl Capture {
    pub fn needs_ctags(&self) -> bool {
        self.samples
            .iter()
            .flat_map(|sample| sample.frames.iter())
            .any(Frame::needs_ctags)
    }
}

#[derive(Debug, Clone)]
pub struct AdapterInput {
    pub bytes: Vec<u8>,
    pub path: PathBuf,
}

pub trait ProfileAdapter: Sync {
    fn id(&self) -> &'static str;
    fn parse(&self, input: &AdapterInput, side: Side) -> Result<Capture>;

    fn parse_json_value(
        &self,
        _value: &Value,
        input: &AdapterInput,
        side: Side,
    ) -> Result<Capture> {
        self.parse(input, side)
    }
}

static ADAPTERS: [&'static dyn ProfileAdapter; 6] = [
    &folded::FoldedAdapter,
    &pprof::PprofAdapter,
    &cpuprofile::CpuprofileAdapter,
    &speedscope::SpeedscopeAdapter,
    &perf_script::PerfScriptAdapter,
    &jfr_json::JfrJsonAdapter,
];

pub const SUPPORTED_IDS: &str = "folded, pprof, cpuprofile, speedscope, perf-script, jfr-json";

pub fn adapter_ids() -> Vec<&'static str> {
    ADAPTERS.iter().map(|a| a.id()).collect()
}

pub fn find_adapter(id: &str) -> Option<&'static dyn ProfileAdapter> {
    ADAPTERS.iter().copied().find(|a| a.id() == id)
}

pub fn adapter_for_id(id: &str, side: Side) -> Result<&'static dyn ProfileAdapter> {
    find_adapter(id)
        .ok_or_else(|| anyhow!("unknown {side} format '{id}'; supported formats: {SUPPORTED_IDS}"))
}

fn extension_adapter(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".speedscope.json") {
        return Some("speedscope");
    }
    if name.ends_with(".jfr.json") || name.ends_with(".jfr-json") {
        return Some("jfr-json");
    }
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "pprof" => Some("pprof"),
        "cpuprofile" => Some("cpuprofile"),
        "perf" | "perf-script" => Some("perf-script"),
        "folded" => Some("folded"),
        _ => None,
    }
}

fn json_markers(value: &Value) -> Result<Vec<&'static str>> {
    let mut matches = Vec::new();
    let obj = value.as_object();
    let is_speedscope = obj.is_some_and(|o| {
        o.get("$schema")
            .and_then(Value::as_str)
            .is_some_and(|s| s.to_ascii_lowercase().contains("speedscope"))
            || o.get("profiles")
                .and_then(Value::as_array)
                .is_some_and(|profiles| {
                    !profiles.is_empty()
                        && profiles.iter().all(|p| {
                            matches!(
                                p.get("type").and_then(Value::as_str),
                                Some("sampled" | "evented")
                            )
                        })
                })
    });
    if is_speedscope {
        matches.push("speedscope");
    }
    let is_cpuprofile = obj.is_some_and(|o| {
        o.get("nodes")
            .and_then(Value::as_array)
            .is_some_and(|nodes| {
                !nodes.is_empty()
                    && (nodes.iter().any(|n| n.get("callFrame").is_some())
                        || o.get("samples").is_some()
                        || o.get("startTime").is_some()
                        || o.get("endTime").is_some())
            })
    });
    if is_cpuprofile {
        matches.push("cpuprofile");
    }
    let is_jfr = obj.is_some_and(|o| {
        o.get("recording").is_some_and(Value::is_object)
            || o.get("events")
                .and_then(Value::as_array)
                .is_some_and(|events| {
                    events.iter().any(|e| {
                        e.get("type")
                            .and_then(Value::as_str)
                            .is_some_and(|t| t.starts_with("jdk."))
                            || e.get("type").and_then(Value::as_object).is_some()
                    })
                })
    }) || value.as_array().is_some_and(|events| {
        events.iter().any(|e| {
            e.get("type")
                .and_then(Value::as_str)
                .is_some_and(|t| t.starts_with("jdk."))
        })
    });
    if is_jfr {
        matches.push("jfr-json");
    }
    Ok(matches)
}

fn detect_adapter_with_value(
    input: &AdapterInput,
    side: Side,
) -> Result<(&'static dyn ProfileAdapter, Option<Value>)> {
    if input.bytes.starts_with(&[0x1f, 0x8b]) {
        return Ok((adapter_for_id("pprof", side)?, None));
    }
    let text = String::from_utf8_lossy(&input.bytes);
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        match serde_json::from_str::<Value>(trimmed) {
            Ok(value) => {
                let matches = json_markers(&value)?;
                if matches.len() > 1 {
                    bail!(
                        "{side} profile matched multiple adapters ({}); pass --{side}-format <ID> (supported: {SUPPORTED_IDS})",
                        matches.join(", ")
                    );
                }
                let adapter_id = if let Some(id) = matches.first() {
                    *id
                } else if let Some(id) = extension_adapter(&input.path).filter(|id| *id != "folded")
                {
                    id
                } else {
                    bail!(
                        "{side} profile is unrecognized JSON; pass --{side}-format <ID> (supported: {SUPPORTED_IDS})"
                    );
                };
                return Ok((adapter_for_id(adapter_id, side)?, Some(value)));
            }
            Err(err) => {
                if let Some(id) = extension_adapter(&input.path).filter(|id| *id != "folded") {
                    return Ok((adapter_for_id(id, side)?, None));
                }
                bail!(
                    "{side} profile is invalid JSON ({err}); pass --{side}-format <ID> (supported: {SUPPORTED_IDS})"
                );
            }
        }
    }
    if perf_script::looks_like_perf_script(&text) {
        return Ok((adapter_for_id("perf-script", side)?, None));
    }
    if let Some(id) = extension_adapter(&input.path).filter(|id| *id != "folded") {
        return Ok((adapter_for_id(id, side)?, None));
    }
    Ok((adapter_for_id("folded", side)?, None))
}

pub fn detect_adapter(input: &AdapterInput, side: Side) -> Result<&'static dyn ProfileAdapter> {
    detect_adapter_with_value(input, side).map(|(adapter, _)| adapter)
}

pub fn parse_capture(
    input: &AdapterInput,
    explicit_format: Option<&str>,
    side: Side,
) -> Result<Capture> {
    let (adapter, value) = match explicit_format {
        Some(id) => (adapter_for_id(id, side)?, None),
        None => detect_adapter_with_value(input, side)?,
    };
    let mut capture = match &value {
        Some(value) => adapter.parse_json_value(value, input, side)?,
        None => adapter.parse(input, side)?,
    };
    capture.format = adapter.id();
    normalize_capture(&mut capture, side, adapter.id())?;
    Ok(capture)
}

fn hash_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash ^= 0xff;
    hash.wrapping_mul(0x100000001b3)
}

fn hash_opt_str(hash: u64, value: Option<&str>) -> u64 {
    hash_bytes(hash, value.unwrap_or("").as_bytes())
}

fn hash_stack_identity(frames: &[Frame]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for frame in frames {
        hash = hash_bytes(hash, frame.name.as_bytes());
        hash = hash_opt_str(hash, frame.qualified_name.as_deref());
        hash = hash_opt_str(hash, frame.scope.as_deref());
        hash = hash_opt_str(hash, frame.file.as_deref());
    }
    hash
}

fn same_frame_identity(a: &Frame, b: &Frame) -> bool {
    a.name == b.name
        && a.qualified_name == b.qualified_name
        && a.scope == b.scope
        && a.file == b.file
}

fn same_stack_identity(a: &[Frame], b: &[Frame]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(left, right)| same_frame_identity(left, right))
}

fn cmp_frame_identity(a: &Frame, b: &Frame) -> Ordering {
    (
        a.name.as_str(),
        a.qualified_name.as_deref(),
        a.scope.as_deref(),
        a.file.as_deref(),
    )
        .cmp(&(
            b.name.as_str(),
            b.qualified_name.as_deref(),
            b.scope.as_deref(),
            b.file.as_deref(),
        ))
}

fn cmp_stack_identity(a: &[Frame], b: &[Frame]) -> Ordering {
    for (left, right) in a.iter().zip(b.iter()) {
        let ord = cmp_frame_identity(left, right);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

pub fn normalize_capture(capture: &mut Capture, side: Side, adapter_id: &str) -> Result<()> {
    let mut merged: Vec<(Vec<Frame>, u64)> = Vec::new();
    let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
    for sample in capture.samples.drain(..) {
        if sample.frames.is_empty() {
            bail!("{side} {adapter_id}: sample stack has no frames");
        }
        let hash = hash_stack_identity(&sample.frames);
        let mut existing = None;
        if let Some(indices) = buckets.get(&hash) {
            for &idx in indices {
                if same_stack_identity(&merged[idx].0, &sample.frames) {
                    existing = Some(idx);
                    break;
                }
            }
        }
        match existing {
            Some(idx) => {
                merged[idx].1 = merged[idx].1.saturating_add(sample.weight);
            }
            None => {
                let idx = merged.len();
                buckets.entry(hash).or_default().push(idx);
                merged.push((sample.frames, sample.weight));
            }
        }
    }
    merged.sort_by(|a, b| cmp_stack_identity(&a.0, &b.0));
    capture.samples = merged
        .into_iter()
        .map(|(frames, weight)| CaptureSample { frames, weight })
        .collect();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, bytes: &[u8]) -> AdapterInput {
        AdapterInput {
            bytes: bytes.to_vec(),
            path: PathBuf::from(name),
        }
    }

    fn frame(name: &str, line: Option<u32>) -> Frame {
        Frame {
            name: name.to_string(),
            qualified_name: None,
            scope: None,
            file: Some("src/a.py".to_string()),
            line,
            kind: None,
            signature: None,
            is_test: None,
        }
    }

    #[test]
    fn normalize_aggregates_by_identity_ignoring_line_metadata() {
        let mut capture = Capture {
            format: "folded",
            samples: vec![
                CaptureSample {
                    frames: vec![frame("a", Some(1)), frame("b", Some(2))],
                    weight: 3,
                },
                CaptureSample {
                    frames: vec![frame("a", Some(9)), frame("b", Some(8))],
                    weight: 5,
                },
            ],
        };
        normalize_capture(&mut capture, Side::Base, "folded").unwrap();
        assert_eq!(capture.samples.len(), 1);
        assert_eq!(capture.samples[0].weight, 8);
    }

    #[test]
    fn normalize_rejects_empty_stack() {
        let mut capture = Capture {
            format: "folded",
            samples: vec![CaptureSample {
                frames: Vec::new(),
                weight: 1,
            }],
        };
        let err = normalize_capture(&mut capture, Side::Base, "folded").unwrap_err();
        assert!(format!("{err:#}").contains("base folded: sample stack has no frames"));
    }

    #[test]
    fn empty_and_comment_only_inputs_detect_folded() {
        for bytes in [b"".as_slice(), b"# comment\n\n".as_slice()] {
            let capture = parse_capture(&input("empty.folded", bytes), None, Side::Base).unwrap();
            assert_eq!(capture.format, "folded");
            assert!(capture.samples.is_empty());
        }
    }

    #[test]
    fn malformed_folded_detects_folded_and_keeps_line_error() {
        let err = parse_capture(&input("bad.folded", b"a;b nope\n"), None, Side::Base).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("base profile line 1"), "{msg}");
        assert!(msg.contains("invalid sample count"), "{msg}");
    }

    #[test]
    fn malformed_cpuprofile_extension_selects_adapter_error() {
        let err =
            parse_capture(&input("bad.cpuprofile", b"{not json"), None, Side::Target).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("target cpuprofile"), "{msg}");
        assert!(msg.contains("invalid JSON"), "{msg}");
    }

    #[test]
    fn speedscope_without_schema_is_detected() {
        let bytes = br#"{"shared":{"frames":[{"name":"f"}]},"profiles":[{"type":"sampled","samples":[[0]],"unit":"none"}]}"#;
        let capture = parse_capture(&input("profile.json", bytes), None, Side::Base).unwrap();
        assert_eq!(capture.format, "speedscope");
        assert_eq!(capture.samples.len(), 1);
    }

    #[test]
    fn ambiguous_json_markers_fail_with_guidance() {
        let bytes = br#"{"profiles":[{"type":"sampled"}],"nodes":[{"callFrame":{}}],"samples":[]}"#;
        let err = parse_capture(&input("x.json", bytes), None, Side::Base).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("matched multiple adapters"), "{msg}");
        assert!(msg.contains("--base-format"), "{msg}");
    }

    #[test]
    fn unknown_format_lists_supported_ids() {
        let err =
            parse_capture(&input("x.folded", b"a 1\n"), Some("nope"), Side::Target).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("unknown target format 'nope'"), "{msg}");
        assert!(msg.contains("pprof"), "{msg}");
    }
}
