use crate::adapters::{AdapterInput, Capture, CaptureSample, Frame, ProfileAdapter};
use crate::util::{clean_adapter_file, Side};
use anyhow::{anyhow, bail, Result};
use serde_json::Value;

pub struct SpeedscopeAdapter;

#[derive(Debug, Clone)]
enum Unit {
    Time(f64),
    NonTime(String),
}

impl Unit {
    fn parse(raw: Option<&str>, side: Side) -> Result<Self> {
        let raw = raw.unwrap_or("none").trim().to_ascii_lowercase();
        let unit = match raw.as_str() {
            "nanoseconds" => Unit::Time(1.0),
            "microseconds" => Unit::Time(1_000.0),
            "milliseconds" => Unit::Time(1_000_000.0),
            "seconds" => Unit::Time(1_000_000_000.0),
            "none" | "bytes" => Unit::NonTime(raw),
            other => {
                bail!("{side} speedscope: unsupported unit '{other}'")
            }
        };
        Ok(unit)
    }

    fn to_nanos(&self, raw: f64, side: Side) -> Result<Option<u64>> {
        if !raw.is_finite() {
            bail!("{side} speedscope: non-finite weight or timestamp");
        }
        if raw < 0.0 {
            bail!("{side} speedscope: negative weight or timestamp {raw}");
        }
        let scaled = match self {
            Unit::Time(factor) => (raw * factor).round(),
            Unit::NonTime(_) => {
                if raw == 0.0 {
                    0.0
                } else {
                    raw.round().max(1.0)
                }
            }
        };
        if scaled <= 0.0 {
            return Ok(None);
        }
        if scaled > u64::MAX as f64 {
            bail!("{side} speedscope: weight exceeds u64 range");
        }
        Ok(Some(scaled as u64))
    }
}

fn frame_at(frames: &[Value], index: u64, side: Side) -> Result<Frame> {
    let value = usize::try_from(index)
        .ok()
        .and_then(|i| frames.get(i))
        .ok_or_else(|| anyhow!("{side} speedscope: frame index {index} out of range"))?;
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("{side} speedscope: frame {index} missing name"))?;
    let file = value
        .get("file")
        .and_then(Value::as_str)
        .and_then(clean_adapter_file);
    let line = value
        .get("line")
        .and_then(Value::as_i64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0);
    Ok(Frame {
        name: name.to_string(),
        qualified_name: None,
        scope: None,
        file,
        line,
        kind: None,
        signature: None,
        is_test: None,
    })
}

fn index_from_value(value: &Value, side: Side) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| anyhow!("{side} speedscope: frame index must be a non-negative integer"))
}

fn frame_index(frame_count: usize, index: u64, side: Side) -> Result<usize> {
    usize::try_from(index)
        .ok()
        .filter(|idx| *idx < frame_count)
        .ok_or_else(|| anyhow!("{side} speedscope: frame index {index} out of range"))
}

fn ensure_frame_cached(
    frames: &[Value],
    cache: &mut [Option<Frame>],
    index: u64,
    side: Side,
) -> Result<()> {
    let idx = frame_index(frames.len(), index, side)?;
    if cache[idx].is_none() {
        cache[idx] = Some(frame_at(frames, index, side)?);
    }
    Ok(())
}

fn cached_frame(
    frames: &[Value],
    cache: &mut [Option<Frame>],
    index: u64,
    side: Side,
) -> Result<Frame> {
    let idx = frame_index(frames.len(), index, side)?;
    if let Some(frame) = &cache[idx] {
        return Ok(frame.clone());
    }
    let frame = frame_at(frames, index, side)?;
    cache[idx] = Some(frame.clone());
    Ok(frame)
}

impl ProfileAdapter for SpeedscopeAdapter {
    fn id(&self) -> &'static str {
        "speedscope"
    }

    fn parse(&self, input: &AdapterInput, side: Side) -> Result<Capture> {
        let root: Value = serde_json::from_slice(&input.bytes)
            .map_err(|err| anyhow!("{side} speedscope: invalid JSON: {err}"))?;
        self.parse_profile(&root, side)
    }

    fn parse_json_value(
        &self,
        value: &Value,
        _input: &AdapterInput,
        side: Side,
    ) -> Result<Capture> {
        self.parse_profile(value, side)
    }
}

impl SpeedscopeAdapter {
    fn parse_profile(&self, root: &Value, side: Side) -> Result<Capture> {
        let frames = root
            .get("shared")
            .and_then(|s| s.get("frames"))
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("{side} speedscope: missing shared.frames"))?;
        let profiles = root
            .get("profiles")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("{side} speedscope: missing profiles array"))?;

        let mut time_seen = false;
        let mut non_time_unit: Option<String> = None;
        let mut parsed_units: Vec<Unit> = Vec::new();
        for profile in profiles {
            let unit = Unit::parse(profile.get("unit").and_then(Value::as_str), side)?;
            match &unit {
                Unit::Time(_) => {
                    if non_time_unit.is_some() {
                        bail!("{side} speedscope: mixed time and non-time units");
                    }
                    time_seen = true;
                }
                Unit::NonTime(u) => {
                    if time_seen {
                        bail!("{side} speedscope: mixed time and non-time units");
                    }
                    if let Some(prev) = &non_time_unit {
                        if prev != u {
                            bail!("{side} speedscope: mixed incompatible units");
                        }
                    } else {
                        non_time_unit = Some(u.clone());
                    }
                }
            }
            parsed_units.push(unit);
        }

        let mut samples = Vec::new();
        let mut frame_cache: Vec<Option<Frame>> = vec![None; frames.len()];
        for (profile, unit) in profiles.iter().zip(parsed_units.iter()) {
            let profile_type = profile
                .get("type")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("{side} speedscope: profile missing type"))?;
            match profile_type {
                "sampled" => {
                    let stacks = profile
                        .get("samples")
                        .and_then(Value::as_array)
                        .ok_or_else(|| {
                            anyhow!("{side} speedscope: sampled profile missing samples")
                        })?;
                    let weights = profile.get("weights").and_then(Value::as_array);
                    if let Some(weights) = weights {
                        if weights.len() != stacks.len() {
                            bail!("{side} speedscope: samples and weights length mismatch");
                        }
                    }
                    for (i, stack) in stacks.iter().enumerate() {
                        let stack = stack.as_array().ok_or_else(|| {
                            anyhow!(
                                "{side} speedscope: sample {i} is not an array of frame indices"
                            )
                        })?;
                        if stack.is_empty() {
                            bail!("{side} speedscope: sample {i} has an empty stack");
                        }
                        let weight = match weights {
                            Some(weights) => {
                                let raw = weights[i].as_f64().ok_or_else(|| {
                                    anyhow!("{side} speedscope: weight {i} is not numeric")
                                })?;
                                match unit.to_nanos(raw, side)? {
                                    Some(w) => w,
                                    None => continue,
                                }
                            }
                            None => 1,
                        };
                        let mut out_frames = Vec::with_capacity(stack.len());
                        for idx in stack {
                            let frame_index = index_from_value(idx, side)?;
                            out_frames.push(cached_frame(
                                frames,
                                &mut frame_cache,
                                frame_index,
                                side,
                            )?);
                        }
                        samples.push(CaptureSample {
                            frames: out_frames,
                            weight,
                        });
                    }
                }
                "evented" => {
                    let events =
                        profile
                            .get("events")
                            .and_then(Value::as_array)
                            .ok_or_else(|| {
                                anyhow!("{side} speedscope: evented profile missing events")
                            })?;
                    let mut open: Vec<u64> = Vec::new();
                    let mut last_at: Option<f64> = None;
                    for (i, event) in events.iter().enumerate() {
                        let kind = event
                            .get("type")
                            .and_then(Value::as_str)
                            .ok_or_else(|| anyhow!("{side} speedscope: event {i} missing type"))?;
                        let at = event.get("at").and_then(Value::as_f64).ok_or_else(|| {
                            anyhow!("{side} speedscope: event {i} missing numeric at")
                        })?;
                        if !at.is_finite() {
                            bail!("{side} speedscope: event {i} has non-finite timestamp");
                        }
                        if let Some(prev) = last_at {
                            if at < prev {
                                bail!("{side} speedscope: event {i} timestamp moved backwards");
                            }
                            let delta = at - prev;
                            if delta > 0.0 && !open.is_empty() {
                                if let Some(weight) = unit.to_nanos(delta, side)? {
                                    let mut stack_frames = Vec::with_capacity(open.len());
                                    for idx in &open {
                                        stack_frames.push(cached_frame(
                                            frames,
                                            &mut frame_cache,
                                            *idx,
                                            side,
                                        )?);
                                    }
                                    samples.push(CaptureSample {
                                        frames: stack_frames,
                                        weight,
                                    });
                                }
                            }
                        }
                        last_at = Some(at);
                        let frame = event
                            .get("frame")
                            .map(|v| index_from_value(v, side))
                            .transpose()?;
                        match kind {
                            "O" => {
                                let idx = frame.ok_or_else(|| {
                                    anyhow!("{side} speedscope: open event {i} missing frame")
                                })?;
                                ensure_frame_cached(frames, &mut frame_cache, idx, side)?;
                                open.push(idx);
                            }
                            "C" => {
                                let idx = frame.ok_or_else(|| {
                                    anyhow!("{side} speedscope: close event {i} missing frame")
                                })?;
                                let top = open.pop().ok_or_else(|| {
                                    anyhow!("{side} speedscope: close event {i} with empty stack")
                                })?;
                                if top != idx {
                                    bail!(
                                        "{side} speedscope: close event {i} closes frame {idx} but top is {top}"
                                    );
                                }
                            }
                            other => {
                                bail!("{side} speedscope: unsupported event type '{other}'")
                            }
                        }
                    }
                    if !open.is_empty() {
                        bail!("{side} speedscope: evented profile has unclosed frames");
                    }
                }
                other => {
                    bail!("{side} speedscope: unsupported profile type '{other}'")
                }
            }
        }
        Ok(Capture {
            format: "speedscope",
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{parse_capture, AdapterInput};

    fn input(json: &str) -> AdapterInput {
        AdapterInput {
            bytes: json.as_bytes().to_vec(),
            path: "x.speedscope.json".into(),
        }
    }

    fn frames_json() -> &'static str {
        r#""frames":[{"name":"main","file":"src/app.ts","line":3},{"name":"work"}]"#
    }

    #[test]
    fn converts_fractional_evented_intervals_to_nanoseconds() {
        let json = format!(
            r#"{{"shared":{{{}}},"profiles":[{{"type":"evented","unit":"milliseconds","events":[
              {{"type":"O","frame":0,"at":0}},{{"type":"O","frame":1,"at":1.5}},
              {{"type":"C","frame":1,"at":3.25}},{{"type":"C","frame":0,"at":4}}
            ]}}]}}"#,
            frames_json()
        );
        let capture = parse_capture(&input(&json), Some("speedscope"), Side::Base).unwrap();
        assert_eq!(capture.samples.len(), 2);
        let one = capture
            .samples
            .iter()
            .find(|s| s.frames.len() == 1)
            .unwrap();
        assert_eq!(one.frames[0].name, "main");
        assert_eq!(one.frames[0].file.as_deref(), Some("src/app.ts"));
        assert_eq!(one.frames[0].line, Some(3));
        assert_eq!(one.weight, 1_500_000 + 750_000);
        let two = capture
            .samples
            .iter()
            .find(|s| s.frames.len() == 2)
            .unwrap();
        assert_eq!(two.weight, 1_750_000);
        assert_eq!(two.frames[1].name, "work");
    }

    #[test]
    fn sampled_default_weights_and_mixed_units() {
        let json = format!(
            r#"{{"shared":{{{}}},"profiles":[{{"type":"sampled","unit":"none","samples":[[0],[0,1]]}}]}}"#,
            frames_json()
        );
        let capture = parse_capture(&input(&json), Some("speedscope"), Side::Base).unwrap();
        assert_eq!(capture.samples.len(), 2);
        assert!(capture.samples.iter().all(|s| s.weight == 1));

        let mixed = format!(
            r#"{{"shared":{{{}}},"profiles":[
              {{"type":"sampled","unit":"milliseconds","samples":[[0]],"weights":[1.5]}},
              {{"type":"sampled","unit":"bytes","samples":[[0]],"weights":[10]}}
            ]}}"#,
            frames_json()
        );
        let err = parse_capture(&input(&mixed), Some("speedscope"), Side::Target).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("mixed time and non-time"), "{msg}");
    }

    #[test]
    fn rejects_unmatched_close_event() {
        let json = format!(
            r#"{{"shared":{{{}}},"profiles":[{{"type":"evented","unit":"milliseconds","events":[{{"type":"C","frame":0,"at":0}}]}}]}}"#,
            frames_json()
        );
        let err = parse_capture(&input(&json), Some("speedscope"), Side::Base).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("base speedscope"), "{msg}");
    }
}
