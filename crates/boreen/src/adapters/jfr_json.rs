use crate::adapters::{AdapterInput, Capture, CaptureSample, Frame, ProfileAdapter};
use crate::util::Side;
use anyhow::{anyhow, bail, Result};
use serde_json::Value;

pub struct JfrJsonAdapter;

fn event_type(event: &Value) -> Option<&str> {
    event.get("type").and_then(|t| match t {
        Value::String(s) => Some(s.as_str()),
        Value::Object(_) => t.get("name").and_then(Value::as_str),
        _ => None,
    })
}

fn values_object(event: &Value) -> &Value {
    event.get("values").unwrap_or(event)
}

fn method_type_name(method: &Value) -> Option<String> {
    let ty = method.get("type")?;
    match ty {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Object(_) => ty
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        _ => None,
    }
}

impl JfrJsonAdapter {
    fn parse_value(&self, root: &Value, side: Side) -> Result<Capture> {
        let events: &[Value] = if let Some(events) = root
            .get("recording")
            .and_then(|r| r.get("events"))
            .and_then(Value::as_array)
        {
            events.as_slice()
        } else if let Some(events) = root.get("events").and_then(Value::as_array) {
            events.as_slice()
        } else if let Some(events) = root.as_array() {
            events.as_slice()
        } else {
            bail!("{side} jfr-json: expected events array or recording.events");
        };

        let mut samples = Vec::new();
        for (event_index, event) in events.iter().enumerate() {
            if event_type(event) != Some("jdk.ExecutionSample") {
                continue;
            }
            let values = values_object(event);
            let stack = values
                .get("stackTrace")
                .and_then(|s| s.get("frames"))
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    anyhow!(
                        "{side} jfr-json event {event_index}: ExecutionSample missing stackTrace.frames"
                    )
                })?;
            let mut frames = Vec::new();
            for raw_frame in stack.iter().rev() {
                let Some(method) = raw_frame.get("method").filter(|m| !m.is_null()) else {
                    continue;
                };
                let name = method
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        anyhow!("{side} jfr-json event {event_index}: frame method missing name")
                    })?;
                let scope = method_type_name(method);
                let qualified_name = match &scope {
                    Some(scope_name) => Some(format!("{scope_name}::{name}")),
                    None => Some(name.to_string()),
                };
                let line = raw_frame
                    .get("lineNumber")
                    .and_then(Value::as_i64)
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0);
                frames.push(Frame {
                    name: name.to_string(),
                    qualified_name,
                    scope,
                    file: None,
                    line,
                    kind: None,
                    signature: None,
                    is_test: None,
                });
            }
            if !frames.is_empty() {
                samples.push(CaptureSample { frames, weight: 1 });
            }
        }
        Ok(Capture {
            format: "jfr-json",
            samples,
        })
    }
}

impl ProfileAdapter for JfrJsonAdapter {
    fn id(&self) -> &'static str {
        "jfr-json"
    }

    fn parse(&self, input: &AdapterInput, side: Side) -> Result<Capture> {
        let root: Value = serde_json::from_slice(&input.bytes)
            .map_err(|err| anyhow!("{side} jfr-json: invalid JSON: {err}"))?;
        self.parse_value(&root, side)
    }

    fn parse_json_value(
        &self,
        value: &Value,
        _input: &AdapterInput,
        side: Side,
    ) -> Result<Capture> {
        self.parse_value(value, side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{parse_capture, AdapterInput};

    fn input(json: &str) -> AdapterInput {
        AdapterInput {
            bytes: json.as_bytes().to_vec(),
            path: "recording.jfr.json".into(),
        }
    }

    #[test]
    fn parses_execution_samples_reverses_frames_and_ignores_other_events() {
        let json = r#"{
          "recording": {"events": [
            {"type": "jdk.ExecutionSample", "values": {"stackTrace": {"frames": [
              {"method": {"type": {"name": "com.acme.OrderService"}, "name": "createOrder"}, "lineNumber": 42},
              {"method": {"type": {"name": "com.acme.Caller"}, "name": "run"}, "lineNumber": -1},
              {"method": null}
            ]}}},
            {"type": "jdk.CPULoad", "values": {"jvmUser": 0.5}},
            {"type": "jdk.ExecutionSample", "values": {"stackTrace": {"frames": []}}}
          ]}
        }"#;
        let capture = parse_capture(&input(json), None, Side::Base).unwrap();
        assert_eq!(capture.format, "jfr-json");
        assert_eq!(capture.samples.len(), 1);
        let sample = &capture.samples[0];
        assert_eq!(sample.weight, 1);
        assert_eq!(sample.frames.len(), 2);
        assert_eq!(sample.frames[0].name, "run");
        assert_eq!(sample.frames[0].scope.as_deref(), Some("com.acme.Caller"));
        assert_eq!(sample.frames[0].line, None);
        assert_eq!(sample.frames[1].name, "createOrder");
        assert_eq!(
            sample.frames[1].scope.as_deref(),
            Some("com.acme.OrderService")
        );
        assert_eq!(sample.frames[1].line, Some(42));
    }

    #[test]
    fn rejects_malformed_selected_event_with_event_index() {
        let json = r#"{"recording":{"events":[
          {"type":"jdk.CPULoad","values":{}},
          {"type":"jdk.ExecutionSample","values":{}}
        ]}}"#;
        let err = parse_capture(&input(json), None, Side::Target).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("target jfr-json event 1"), "{msg}");
        assert!(msg.contains("stackTrace.frames"), "{msg}");
    }
}
