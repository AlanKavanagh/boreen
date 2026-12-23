use crate::adapters::{AdapterInput, Capture, CaptureSample, Frame, ProfileAdapter};
use crate::util::{clean_adapter_file, Side};
use anyhow::{anyhow, bail, Result};
use flate2::read::GzDecoder;
use prost::Message;
use std::collections::HashMap;
use std::io::Read;

const MAX_DECOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, PartialEq, Message)]
struct Profile {
    #[prost(message, repeated, tag = "1")]
    sample_type: Vec<ValueType>,
    #[prost(message, repeated, tag = "2")]
    sample: Vec<Sample>,
    #[prost(message, repeated, tag = "4")]
    location: Vec<Location>,
    #[prost(message, repeated, tag = "5")]
    function: Vec<Function>,
    #[prost(string, repeated, tag = "6")]
    string_table: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
struct ValueType {
    #[prost(int64, tag = "1")]
    r#type: i64,
}

#[derive(Clone, PartialEq, Message)]
struct Sample {
    #[prost(uint64, repeated, tag = "1")]
    location_id: Vec<u64>,
    #[prost(int64, repeated, tag = "2")]
    value: Vec<i64>,
}

#[derive(Clone, PartialEq, Message)]
struct Location {
    #[prost(uint64, tag = "1")]
    id: u64,
    #[prost(message, repeated, tag = "4")]
    line: Vec<Line>,
}

#[derive(Clone, PartialEq, Message)]
struct Line {
    #[prost(uint64, tag = "1")]
    function_id: u64,
    #[prost(int64, tag = "2")]
    line: i64,
}

#[derive(Clone, PartialEq, Message)]
struct Function {
    #[prost(uint64, tag = "1")]
    id: u64,
    #[prost(int64, tag = "2")]
    name: i64,
    #[prost(int64, tag = "3")]
    system_name: i64,
    #[prost(int64, tag = "4")]
    filename: i64,
    #[prost(int64, tag = "5")]
    start_line: i64,
}

pub struct PprofAdapter;

fn string_at(table: &[String], index: i64) -> &str {
    usize::try_from(index)
        .ok()
        .and_then(|idx| table.get(idx))
        .map(String::as_str)
        .unwrap_or("")
}

fn value_index(profile: &Profile) -> usize {
    let names: Vec<String> = profile
        .sample_type
        .iter()
        .map(|vt| string_at(&profile.string_table, vt.r#type).to_ascii_lowercase())
        .collect();
    names
        .iter()
        .position(|n| matches!(n.as_str(), "samples" | "count"))
        .or_else(|| {
            names
                .iter()
                .position(|n| matches!(n.as_str(), "cpu" | "time"))
        })
        .unwrap_or(0)
}

fn readable_symbol(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    format!("{:#}", rustc_demangle::demangle(trimmed))
}

fn scope_before_leaf<'a>(qualified: &'a str, leaf: &str) -> Option<&'a str> {
    if qualified == leaf {
        return None;
    }
    qualified
        .strip_suffix(leaf)
        .map(|prefix| prefix.trim_end_matches(['.', ':']))
        .filter(|prefix| !prefix.is_empty())
}

fn frame_for_function(function: &Function, line: &Line, table: &[String]) -> Option<Frame> {
    let name_text = readable_symbol(string_at(table, function.name));
    let system_text = readable_symbol(string_at(table, function.system_name));
    let raw_name = if !name_text.is_empty() {
        name_text.as_str()
    } else {
        system_text.as_str()
    };
    if raw_name.is_empty() {
        return None;
    }
    let leaf = raw_name
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(raw_name)
        .trim();
    if leaf.is_empty() {
        return None;
    }
    let readable_name = if scope_before_leaf(raw_name, leaf).is_some() {
        raw_name
    } else if scope_before_leaf(&system_text, leaf).is_some() {
        system_text.as_str()
    } else {
        raw_name
    };
    let qualified = readable_name.to_string();
    let scope = scope_before_leaf(readable_name, leaf).map(str::to_string);
    let filename = string_at(table, function.filename);
    let file = if filename.trim().is_empty() {
        None
    } else {
        clean_adapter_file(filename)
    };
    Some(Frame {
        name: leaf.to_string(),
        qualified_name: if qualified.is_empty() {
            None
        } else {
            Some(qualified)
        },
        scope,
        file,
        line: u32::try_from(line.line).ok().filter(|l| *l > 0),
        kind: None,
        signature: None,
        is_test: None,
    })
}

impl ProfileAdapter for PprofAdapter {
    fn id(&self) -> &'static str {
        "pprof"
    }

    fn parse(&self, input: &AdapterInput, side: Side) -> Result<Capture> {
        let mut decoder = GzDecoder::new(input.bytes.as_slice());
        let mut decoded = Vec::new();
        decoder
            .by_ref()
            .take(MAX_DECOMPRESSED_BYTES + 1)
            .read_to_end(&mut decoded)
            .map_err(|err| anyhow!("{side} pprof: invalid gzip data: {err}"))?;
        if decoded.len() as u64 > MAX_DECOMPRESSED_BYTES {
            bail!("{side} pprof: decompressed profile exceeds 64 MiB limit");
        }
        let profile = Profile::decode(decoded.as_slice())
            .map_err(|err| anyhow!("{side} pprof: invalid profile protobuf: {err}"))?;
        let locations: HashMap<u64, &Location> =
            profile.location.iter().map(|loc| (loc.id, loc)).collect();
        let functions: HashMap<u64, &Function> = profile
            .function
            .iter()
            .map(|func| (func.id, func))
            .collect();
        let value_idx = value_index(&profile);
        let mut samples = Vec::new();
        let mut frame_cache: HashMap<(u64, i64), Option<Frame>> = HashMap::new();
        for sample in &profile.sample {
            let weight = sample.value.get(value_idx).copied().unwrap_or(0);
            if weight < 0 {
                bail!("{side} pprof: negative sample weight {weight}");
            }
            let mut frames = Vec::new();
            for location_id in sample.location_id.iter().rev() {
                let Some(location) = locations.get(location_id) else {
                    continue;
                };
                for line in location.line.iter().rev() {
                    let Some(function) = functions.get(&line.function_id) else {
                        continue;
                    };
                    let frame = frame_cache
                        .entry((line.function_id, line.line))
                        .or_insert_with(|| {
                            frame_for_function(function, line, &profile.string_table)
                        });
                    if let Some(frame) = frame {
                        frames.push(frame.clone());
                    }
                }
            }
            if frames.is_empty() {
                continue;
            }
            samples.push(CaptureSample {
                frames,
                weight: weight as u64,
            });
        }
        Ok(Capture {
            format: "pprof",
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::parse_capture;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    fn profile_fixture() -> Profile {
        let strings: Vec<String> = vec![
            "",
            "samples",
            "count",
            "cpu",
            "create_order",
            "pkg.create_order",
            "src/api/orders.go",
            "helper",
            "pkg.helper",
            "src/api/helper.go",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        Profile {
            sample_type: vec![
                ValueType { r#type: 3 },
                ValueType { r#type: 1 },
                ValueType { r#type: 2 },
            ],
            sample: vec![Sample {
                location_id: vec![100],
                value: vec![99, 5, 6],
            }],
            location: vec![Location {
                id: 100,
                line: vec![
                    Line {
                        function_id: 10,
                        line: 10,
                    },
                    Line {
                        function_id: 7,
                        line: 20,
                    },
                ],
            }],
            function: vec![
                Function {
                    id: 10,
                    name: 4,
                    system_name: 5,
                    filename: 6,
                    start_line: 10,
                },
                Function {
                    id: 7,
                    name: 7,
                    system_name: 8,
                    filename: 9,
                    start_line: 20,
                },
            ],
            string_table: strings,
        }
    }

    #[test]
    fn expands_inlined_lines_and_selects_sample_weight() {
        let input = AdapterInput {
            bytes: gzip(&profile_fixture().encode_to_vec()),
            path: std::path::PathBuf::from("x.pprof"),
        };
        let capture = parse_capture(&input, Some("pprof"), Side::Base).unwrap();
        assert_eq!(capture.samples.len(), 1);
        let sample = &capture.samples[0];
        assert_eq!(sample.weight, 5);
        assert_eq!(sample.frames.len(), 2);
        assert_eq!(sample.frames[0].name, "helper");
        assert_eq!(sample.frames[0].scope.as_deref(), Some("pkg"));
        assert_eq!(sample.frames[0].file.as_deref(), Some("src/api/helper.go"));
        assert_eq!(sample.frames[0].line, Some(20));
        assert_eq!(sample.frames[1].name, "create_order");
        assert_eq!(sample.frames[1].file.as_deref(), Some("src/api/orders.go"));
        assert_eq!(sample.frames[1].line, Some(10));
    }

    #[test]
    fn demangles_rust_pprof_symbol_names() {
        let strings: Vec<String> = vec![
            "",
            "samples",
            "cpu",
            "boreen::diagram::base64_encode",
            "_ZN6boreen7diagram13base64_encode17hb0427b7db437c6ccE",
            "crates/boreen/src/diagram.rs",
            "<hashbrown::raw::RawTableInner>::is_bucket_full",
            "_RNvMsa_NtCsgvbsrvnw3yD_9hashbrown3rawNtB5_13RawTableInner14is_bucket_full",
            "/home/runner/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/hashbrown-0.16.1/src/raw/mod.rs",
            "_ZN11miniz_oxide7inflate4core10decompress17h34c3cada1156082cE",
            "src/inflate/core.rs",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let profile = Profile {
            sample_type: vec![ValueType { r#type: 1 }, ValueType { r#type: 2 }],
            sample: vec![Sample {
                location_id: vec![100],
                value: vec![1],
            }],
            location: vec![Location {
                id: 100,
                line: vec![
                    Line {
                        function_id: 30,
                        line: 100,
                    },
                    Line {
                        function_id: 20,
                        line: 2687,
                    },
                    Line {
                        function_id: 10,
                        line: 79,
                    },
                ],
            }],
            function: vec![
                Function {
                    id: 10,
                    name: 3,
                    system_name: 4,
                    filename: 5,
                    start_line: 79,
                },
                Function {
                    id: 20,
                    name: 6,
                    system_name: 7,
                    filename: 8,
                    start_line: 2687,
                },
                Function {
                    id: 30,
                    name: 0,
                    system_name: 9,
                    filename: 10,
                    start_line: 100,
                },
            ],
            string_table: strings,
        };
        let input = AdapterInput {
            bytes: gzip(&profile.encode_to_vec()),
            path: std::path::PathBuf::from("x.pprof"),
        };
        let capture = parse_capture(&input, Some("pprof"), Side::Base).unwrap();
        assert_eq!(capture.samples.len(), 1);
        let frames = &capture.samples[0].frames;
        assert_eq!(frames.len(), 3);

        assert_eq!(frames[0].name, "base64_encode");
        assert_eq!(
            frames[0].qualified_name.as_deref(),
            Some("boreen::diagram::base64_encode")
        );
        assert_eq!(frames[0].scope.as_deref(), Some("boreen::diagram"));
        assert_eq!(
            frames[0].file.as_deref(),
            Some("crates/boreen/src/diagram.rs")
        );
        assert_eq!(frames[0].line, Some(79));

        assert_eq!(frames[1].name, "is_bucket_full");
        assert_eq!(
            frames[1].qualified_name.as_deref(),
            Some("<hashbrown::raw::RawTableInner>::is_bucket_full")
        );
        assert_eq!(
            frames[1].scope.as_deref(),
            Some("<hashbrown::raw::RawTableInner>")
        );
        assert_eq!(frames[1].line, Some(2687));

        assert_eq!(frames[2].name, "decompress");
        assert_eq!(
            frames[2].qualified_name.as_deref(),
            Some("miniz_oxide::inflate::core::decompress")
        );
        assert_eq!(
            frames[2].scope.as_deref(),
            Some("miniz_oxide::inflate::core")
        );
        assert_eq!(frames[2].line, Some(100));
    }

    #[test]
    fn rejects_corrupt_gzip_protobuf_and_oversized_input() {
        let bad_gzip = parse_capture(
            &AdapterInput {
                bytes: b"not gzip".to_vec(),
                path: "x.pprof".into(),
            },
            Some("pprof"),
            Side::Base,
        )
        .unwrap_err();
        assert!(format!("{bad_gzip:#}").contains("base pprof"));

        let bad_proto = parse_capture(
            &AdapterInput {
                bytes: gzip(b"not protobuf"),
                path: "x.pprof".into(),
            },
            Some("pprof"),
            Side::Target,
        )
        .unwrap_err();
        let msg = format!("{bad_proto:#}");
        assert!(msg.contains("target pprof"), "{msg}");
        assert!(msg.contains("invalid profile protobuf"), "{msg}");

        let oversized = parse_capture(
            &AdapterInput {
                bytes: gzip(&vec![0u8; (MAX_DECOMPRESSED_BYTES + 1) as usize]),
                path: "x.pprof".into(),
            },
            Some("pprof"),
            Side::Base,
        )
        .unwrap_err();
        assert!(format!("{oversized:#}").contains("exceeds 64 MiB limit"));
    }
}
