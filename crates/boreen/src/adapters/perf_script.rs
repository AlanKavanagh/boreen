use crate::adapters::{AdapterInput, Capture, CaptureSample, Frame, ProfileAdapter};
use crate::util::Side;
use anyhow::{anyhow, bail, Result};

pub struct PerfScriptAdapter;

pub fn looks_like_perf_script(text: &str) -> bool {
    let mut header_seen = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            if header_seen {
                return true;
            }
        } else {
            header_seen = trimmed.contains(':');
        }
    }
    false
}

fn symbol_from_callchain(line: &str) -> Option<String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let raw = if tokens.len() >= 2 {
        tokens[1]
    } else {
        tokens[0]
    };
    if raw.is_empty() || raw.contains("[unknown]") || raw.starts_with('[') {
        return None;
    }
    let symbol = match raw.rfind("+0x") {
        Some(pos) if pos > 0 => &raw[..pos],
        _ => raw,
    };
    if symbol.is_empty() {
        None
    } else {
        Some(symbol.to_string())
    }
}

fn parse_header(line: &str, side: Side, line_no: usize) -> Result<u64> {
    let Some((_, after)) = line.split_once(':') else {
        bail!("{side} perf-script line {line_no}: expected event header with ':'");
    };
    let tokens: Vec<&str> = after.split_whitespace().collect();
    let Some(first) = tokens.first() else {
        return Ok(1);
    };
    if let Ok(period) = first.parse::<i64>() {
        if period < 0 {
            bail!("{side} perf-script line {line_no}: negative period {period}");
        }
        Ok(period as u64)
    } else {
        Ok(1)
    }
}

impl ProfileAdapter for PerfScriptAdapter {
    fn id(&self) -> &'static str {
        "perf-script"
    }

    fn parse(&self, input: &AdapterInput, side: Side) -> Result<Capture> {
        let text = std::str::from_utf8(&input.bytes)
            .map_err(|err| anyhow!("{side} perf-script: input is not valid UTF-8: {err}"))?;
        let mut samples = Vec::new();
        let mut weight = 1u64;
        let mut frames: Vec<Frame> = Vec::new();
        let mut in_event = false;

        let flush = |frames: &mut Vec<Frame>, weight: u64, samples: &mut Vec<CaptureSample>| {
            if !frames.is_empty() {
                let mut root_to_leaf = frames.clone();
                root_to_leaf.reverse();
                samples.push(CaptureSample {
                    frames: root_to_leaf,
                    weight,
                });
                frames.clear();
            }
        };

        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if raw_line.starts_with(char::is_whitespace) {
                if !in_event {
                    bail!("{side} perf-script line {line_no}: callchain line without event header");
                }
                if let Some(symbol) = symbol_from_callchain(trimmed) {
                    frames.push(Frame::named(symbol));
                }
            } else {
                flush(&mut frames, weight, &mut samples);
                weight = parse_header(trimmed, side, line_no)?;
                in_event = true;
            }
        }
        flush(&mut frames, weight, &mut samples);
        Ok(Capture {
            format: "perf-script",
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{parse_capture, AdapterInput};

    fn input(text: &str) -> AdapterInput {
        AdapterInput {
            bytes: text.as_bytes().to_vec(),
            path: "perf.script".into(),
        }
    }

    #[test]
    fn parses_period_callchains_and_strips_offsets() {
        let text = "\
worker 12 [001] 1.000: 100 cycles:
    ffffffff81000000 helper+0x10 (/bin/app)
    ffffffff81000001 create_order (/bin/app)
";
        let capture = parse_capture(&input(text), None, Side::Base).unwrap();
        assert_eq!(capture.format, "perf-script");
        assert_eq!(capture.samples.len(), 1);
        let sample = &capture.samples[0];
        assert_eq!(sample.weight, 100);
        assert_eq!(
            sample
                .frames
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            vec!["create_order", "helper"]
        );
    }

    #[test]
    fn defaults_period_and_drops_unsymbolized_or_header_only_events() {
        let text = "\
worker 12 [001] 1.000: cycles:
    ffffffff81000000 helper (/bin/app)
worker 12 [001] 2.000: 50 cycles:
    ffffffff81000001 [unknown] ([unknown])
worker 12 [001] 3.000: 40 cycles:
";
        let capture = parse_capture(&input(text), None, Side::Target).unwrap();
        assert_eq!(capture.samples.len(), 1);
        assert_eq!(capture.samples[0].weight, 1);
        assert_eq!(capture.samples[0].frames[0].name, "helper");
    }

    #[test]
    fn rejects_malformed_header_and_orphan_callchain() {
        let err = parse_capture(&input("no colon header\n"), Some("perf-script"), Side::Base)
            .unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("base perf-script line 1"), "{msg}");

        let err = parse_capture(
            &input("    ffffffff81000000 helper (/bin/app)\n"),
            Some("perf-script"),
            Side::Target,
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("target perf-script line 1"));
    }
}
