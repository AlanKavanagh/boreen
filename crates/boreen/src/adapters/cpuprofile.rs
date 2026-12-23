use crate::adapters::{AdapterInput, Capture, CaptureSample, Frame, ProfileAdapter};
use crate::util::Side;
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

const SYNTHETIC_ROOTS: [&str; 4] = ["(root)", "(program)", "(idle)", "(garbage collector)"];

#[derive(Debug, Deserialize)]
struct CpuProfile {
    nodes: Vec<CpuNode>,
    #[serde(default)]
    samples: Option<Vec<u64>>,
}

#[derive(Debug, Deserialize)]
struct CpuNode {
    id: u64,
    #[serde(default)]
    parent: Option<u64>,
    #[serde(default)]
    children: Vec<u64>,
    #[serde(rename = "callFrame")]
    call_frame: CallFrame,
    #[serde(rename = "hitCount", default)]
    hit_count: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct CallFrame {
    #[serde(rename = "functionName", default)]
    function_name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(rename = "lineNumber", default)]
    line_number: Option<i64>,
}

pub struct CpuprofileAdapter;

fn is_synthetic(name: &str) -> bool {
    SYNTHETIC_ROOTS.contains(&name.trim())
}

fn frame_for_node(node: &CpuNode) -> Option<Frame> {
    let name = node.call_frame.function_name.trim();
    if name.is_empty() || is_synthetic(name) {
        return None;
    }
    let line = node
        .call_frame
        .line_number
        .and_then(|n| u32::try_from(n).ok())
        .map(|n| n + 1);
    Some(Frame {
        name: name.to_string(),
        qualified_name: None,
        scope: None,
        file: node
            .call_frame
            .url
            .as_deref()
            .and_then(crate::util::clean_adapter_file),
        line,
        kind: None,
        signature: None,
        is_test: None,
    })
}

impl CpuprofileAdapter {
    fn parse_profile(&self, profile: CpuProfile, side: Side) -> Result<Capture> {
        let mut by_id: HashMap<u64, &CpuNode> = HashMap::new();
        for node in &profile.nodes {
            by_id.insert(node.id, node);
        }
        let mut parents: HashMap<u64, u64> = HashMap::new();
        for node in &profile.nodes {
            for child in &node.children {
                parents.insert(*child, node.id);
            }
        }
        for node in &profile.nodes {
            if let Some(parent) = node.parent {
                if by_id.contains_key(&parent) && !parents.contains_key(&node.id) {
                    parents.insert(node.id, parent);
                }
            }
        }

        let stack_for = |node_id: u64| -> Result<Vec<Frame>> {
            let mut chain = Vec::new();
            let mut cursor = Some(node_id);
            let mut guard = 0usize;
            while let Some(id) = cursor {
                guard += 1;
                if guard > profile.nodes.len() + 1 {
                    anyhow::bail!("{side} cpuprofile: cycle in node parents at node {id}");
                }
                let Some(node) = by_id.get(&id) else {
                    anyhow::bail!("{side} cpuprofile: sample references unknown node {id}");
                };
                chain.push(*node);
                cursor = parents.get(&id).copied();
            }
            let mut frames = Vec::new();
            for node in chain.into_iter().rev() {
                if let Some(frame) = frame_for_node(node) {
                    frames.push(frame);
                }
            }
            Ok(frames)
        };

        let mut samples = Vec::new();
        if let Some(ids) = &profile.samples {
            let mut counts: BTreeMap<u64, u64> = BTreeMap::new();
            for id in ids {
                *counts.entry(*id).or_insert(0) += 1;
            }
            for (node_id, weight) in counts {
                let frames = stack_for(node_id).with_context(|| {
                    format!("{side} cpuprofile: failed to build stack for node {node_id}")
                })?;
                if !frames.is_empty() {
                    samples.push(CaptureSample { frames, weight });
                }
            }
        } else {
            for node in &profile.nodes {
                let weight = node.hit_count.unwrap_or(0);
                if weight == 0 {
                    continue;
                }
                let frames = stack_for(node.id).with_context(|| {
                    format!(
                        "{side} cpuprofile: failed to build stack for node {}",
                        node.id
                    )
                })?;
                if !frames.is_empty() {
                    samples.push(CaptureSample { frames, weight });
                }
            }
        }
        Ok(Capture {
            format: "cpuprofile",
            samples,
        })
    }
}

impl ProfileAdapter for CpuprofileAdapter {
    fn id(&self) -> &'static str {
        "cpuprofile"
    }

    fn parse(&self, input: &AdapterInput, side: Side) -> Result<Capture> {
        let profile: CpuProfile = serde_json::from_slice(&input.bytes)
            .map_err(|err| anyhow!("{side} cpuprofile: invalid JSON: {err}"))?;
        self.parse_profile(profile, side)
    }

    fn parse_json_value(
        &self,
        value: &Value,
        _input: &AdapterInput,
        side: Side,
    ) -> Result<Capture> {
        let profile = CpuProfile::deserialize(value)
            .map_err(|err| anyhow!("{side} cpuprofile: invalid JSON: {err}"))?;
        self.parse_profile(profile, side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{parse_capture, AdapterInput};

    fn input(json: &str, name: &str) -> AdapterInput {
        AdapterInput {
            bytes: json.as_bytes().to_vec(),
            path: name.into(),
        }
    }

    #[test]
    fn rebuilds_children_tree_skips_roots_and_converts_lines() {
        let json = r#"{
          "nodes": [
            {"id": 1, "callFrame": {"functionName": "(root)", "url": "", "lineNumber": -1}, "children": [10]},
            {"id": 10, "callFrame": {"functionName": "create_order", "url": "file:///repo/src/api/orders.py", "lineNumber": 0}, "children": [20]},
            {"id": 20, "callFrame": {"functionName": "helper", "url": "file:///repo/src/api/orders.py", "lineNumber": -1}, "children": []},
            {"id": 2, "callFrame": {"functionName": "(root)", "url": "", "lineNumber": -1}, "children": []}
          ],
          "samples": [20, 20, 2]
        }"#;
        let capture =
            parse_capture(&input(json, "x.cpuprofile"), Some("cpuprofile"), Side::Base).unwrap();
        assert_eq!(capture.samples.len(), 1);
        let sample = &capture.samples[0];
        assert_eq!(sample.weight, 2);
        assert_eq!(sample.frames.len(), 2);
        assert_eq!(sample.frames[0].name, "create_order");
        assert_eq!(sample.frames[0].line, Some(1));
        assert_eq!(
            sample.frames[0].file.as_deref(),
            Some("/repo/src/api/orders.py")
        );
        assert_eq!(sample.frames[1].name, "helper");
        assert_eq!(sample.frames[1].line, None);
    }

    #[test]
    fn hit_count_fallback_and_parent_fallback() {
        let json = r#"{
          "nodes": [
            {"id": 1, "callFrame": {"functionName": "(root)", "url": ""}, "children": [10]},
            {"id": 10, "parent": 1, "callFrame": {"functionName": "run", "url": "node:internal/x", "lineNumber": 5}, "hitCount": 4}
          ]
        }"#;
        let capture = parse_capture(
            &input(json, "x.cpuprofile"),
            Some("cpuprofile"),
            Side::Target,
        )
        .unwrap();
        assert_eq!(capture.samples.len(), 1);
        assert_eq!(capture.samples[0].weight, 4);
        assert_eq!(capture.samples[0].frames[0].name, "run");
        assert_eq!(capture.samples[0].frames[0].line, Some(6));
        assert_eq!(capture.samples[0].frames[0].file, None);
    }

    #[test]
    fn rejects_malformed_json_with_side_and_adapter() {
        let err = parse_capture(&input("{bad", "x.cpuprofile"), None, Side::Target).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("target cpuprofile"), "{msg}");
    }
}
