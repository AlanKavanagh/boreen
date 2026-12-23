use crate::coverage_input::CoverageReport;
use crate::layers::{C4Symbol, Layer, SymbolIndex};
use crate::profile_input::{ResolvedSample, StackSample};
use crate::stdlib::collapse_stdlib_samples;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Added,
    Removed,
    Changed,
    Context,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct InputLabels {
    pub base_profile: String,
    pub target_profile: String,
    pub base_ctags: String,
    pub target_ctags: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_capture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_capture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_coverage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_coverage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_ctags_used: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_ctags_used: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoverageStatus {
    Covered,
    Partial,
    Uncovered,
    Unknown,
}

impl CoverageStatus {
    /// Classify aggregate line coverage.
    pub fn from_line_counts(covered: u64, total: u64) -> Self {
        if total == 0 {
            CoverageStatus::Unknown
        } else if covered == 0 {
            CoverageStatus::Uncovered
        } else if covered >= total {
            CoverageStatus::Covered
        } else {
            CoverageStatus::Partial
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolCoverage {
    pub status: CoverageStatus,
    pub covered_lines: u64,
    pub total_lines: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covered_functions: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_functions: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeCoverage {
    pub status: CoverageStatus,
    pub covered_lines: u64,
    pub total_lines: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeCoverage {
    pub status: CoverageStatus,
    pub from_status: CoverageStatus,
    pub to_status: CoverageStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideCoverageTotals {
    pub covered_lines: u64,
    pub total_lines: u64,
    pub matched_files: usize,
    pub unmatched_files: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CoverageSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<SideCoverageTotals>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SideCoverageTotals>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct IgnoredDeltas {
    pub symbol_nodes_added: usize,
    pub symbol_nodes_removed: usize,
    pub symbol_nodes_changed: usize,
    pub symbol_edges_added: usize,
    pub symbol_edges_removed: usize,
}

impl IgnoredDeltas {
    pub fn total(&self) -> usize {
        self.symbol_nodes_added
            + self.symbol_nodes_removed
            + self.symbol_nodes_changed
            + self.symbol_edges_added
            + self.symbol_edges_removed
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramSummary {
    pub base_stacks: usize,
    pub target_stacks: usize,
    pub base_samples: u64,
    pub target_samples: u64,
    pub base_frames: usize,
    pub target_frames: usize,
    pub base_resolved_frames: usize,
    pub target_resolved_frames: usize,
    pub base_ctags_symbols: usize,
    pub target_ctags_symbols: usize,
    pub base_symbols: usize,
    pub target_symbols: usize,
    pub base_edges: usize,
    pub target_edges: usize,
    pub symbol_nodes_added: usize,
    pub symbol_nodes_removed: usize,
    pub symbol_nodes_changed: usize,
    pub symbol_edges_added: usize,
    pub symbol_edges_removed: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored: Option<IgnoredDeltas>,
    pub applicable_layers: Vec<Layer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<CoverageSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdlib: Option<StdlibSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StdlibMember {
    pub qualified_name: String,
    pub file: String,
    #[serde(default)]
    pub line: Option<u32>,
    pub weight_base: u64,
    pub weight_target: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StdlibNodeInfo {
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<StdlibMember>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StdlibSummary {
    pub base_members: usize,
    pub target_members: usize,
    pub base_libraries: usize,
    pub target_libraries: usize,
    pub base_collapsed_symbols: usize,
    pub target_collapsed_symbols: usize,
    pub base_collapsed_edges: usize,
    pub target_collapsed_edges: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolDeltaSummary {
    pub id: String,
    pub name: String,
    pub qualified_name: String,
    pub component_id: String,
    pub file: String,
    pub line: Option<u32>,
    pub kind: Option<String>,
    pub signature: Option<String>,
    pub change: Change,
    pub weight_base: u64,
    pub weight_target: u64,
    #[serde(default)]
    pub is_test: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeRisk {
    pub score: f64,
    pub production_changes: usize,
    pub test_changes: usize,
    pub modifier: f64,
}

impl Default for NodeRisk {
    fn default() -> Self {
        Self {
            score: 0.0,
            production_changes: 0,
            test_changes: 0,
            modifier: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeDelta {
    pub id: String,
    pub change: Change,
    pub system: String,
    pub container: String,
    pub component: String,
    pub label: String,
    pub qualified_name: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub kind: Option<String>,
    pub signature: Option<String>,
    pub weight_base: u64,
    pub weight_target: u64,
    #[serde(default)]
    pub is_test: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_base: Option<NodeCoverage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_target: Option<NodeCoverage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<NodeRisk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdlib: Option<StdlibNodeInfo>,
    pub descendants: Vec<SymbolDeltaSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeDelta {
    pub from: String,
    pub to: String,
    pub change: Change,
    pub weight_base: u64,
    pub weight_target: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<EdgeCoverage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerModel {
    pub layer: Layer,
    pub applicable: bool,
    pub nodes: Vec<NodeDelta>,
    pub edges_added: Vec<EdgeDelta>,
    pub edges_removed: Vec<EdgeDelta>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayDefaults {
    pub hide_tests: bool,
    pub materiality_pct: f64,
}

impl Default for DisplayDefaults {
    fn default() -> Self {
        Self {
            hide_tests: true,
            materiality_pct: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagramModel {
    pub schema_version: u32,
    pub inputs: InputLabels,
    pub defaults: DisplayDefaults,
    pub summary: DiagramSummary,
    pub applicable_layers: Vec<Layer>,
    pub layers: BTreeMap<Layer, LayerModel>,
}

#[derive(Debug, Clone, Default)]
pub struct ProfileGraph {
    pub nodes: BTreeMap<String, u64>,
    pub edges: BTreeMap<(String, String), u64>,
    pub total_samples: u64,
    pub frames_total: usize,
    pub frames_resolved: usize,
}

/// Resolve folded stacks against a side's symbol index.
pub fn resolve_stacks(stacks: &[StackSample], index: &SymbolIndex) -> Vec<ResolvedSample> {
    stacks
        .iter()
        .map(|stack| ResolvedSample {
            symbol_ids: stack
                .frames
                .iter()
                .filter_map(|frame| index.resolve_frame(frame).map(|sym| sym.id.clone()))
                .collect(),
            frame_count: stack.frames.len(),
            weight: stack.weight,
        })
        .collect()
}

/// Resolve folded stacks against a side's symbol index, collapse consecutive
/// duplicate symbols, and aggregate node/edge sample weights.
pub fn build_profile_graph(stacks: &[StackSample], index: &SymbolIndex) -> ProfileGraph {
    build_profile_graph_resolved(&resolve_stacks(stacks, index))
}

pub fn build_profile_graph_resolved(samples: &[ResolvedSample]) -> ProfileGraph {
    let mut node_weights: BTreeMap<&str, u64> = BTreeMap::new();
    let mut edge_weights: BTreeMap<(&str, &str), u64> = BTreeMap::new();

    let mut total_samples = 0u64;
    let mut frames_total = 0usize;
    let mut frames_resolved = 0usize;
    for sample in samples {
        total_samples = total_samples.saturating_add(sample.weight);
        frames_total += sample.frame_count;
        let mut collapsed: Vec<&str> = Vec::with_capacity(sample.symbol_ids.len());
        for id in &sample.symbol_ids {
            frames_resolved += 1;
            if collapsed.last().copied() != Some(id.as_str()) {
                collapsed.push(id.as_str());
            }
        }
        if collapsed.is_empty() {
            continue;
        }

        let unique_nodes: BTreeSet<&str> = collapsed.iter().copied().collect();
        for id in unique_nodes {
            let entry = node_weights.entry(id).or_insert(0);
            *entry = entry.saturating_add(sample.weight);
        }

        let mut unique_edges: BTreeSet<(&str, &str)> = BTreeSet::new();
        for pair in collapsed.windows(2) {
            if pair[0] != pair[1] {
                unique_edges.insert((pair[0], pair[1]));
            }
        }
        for pair in unique_edges {
            let entry = edge_weights.entry(pair).or_insert(0);
            *entry = entry.saturating_add(sample.weight);
        }
    }

    ProfileGraph {
        nodes: node_weights
            .into_iter()
            .map(|(id, weight)| (id.to_string(), weight))
            .collect(),
        edges: edge_weights
            .into_iter()
            .map(|((from, to), weight)| ((from.to_string(), to.to_string()), weight))
            .collect(),
        total_samples,
        frames_total,
        frames_resolved,
    }
}

fn add_edge_weight(
    map: &mut BTreeMap<(String, String), u64>,
    from: String,
    to: String,
    weight: u64,
) {
    let entry = map.entry((from, to)).or_insert(0);
    *entry = entry.saturating_add(weight);
}

fn incident_edges<'a>(
    edges: &'a BTreeMap<(String, String), u64>,
) -> BTreeMap<&'a str, BTreeSet<(&'a str, &'a str)>> {
    let mut incident: BTreeMap<&'a str, BTreeSet<(&'a str, &'a str)>> = BTreeMap::new();
    for (from, to) in edges.keys() {
        let pair = (from.as_str(), to.as_str());
        incident.entry(from.as_str()).or_default().insert(pair);
        incident.entry(to.as_str()).or_default().insert(pair);
    }
    incident
}

fn meets_support(weight: u64, total_samples: u64, threshold_pct: f64) -> bool {
    if threshold_pct <= 0.0 {
        return true;
    }
    if total_samples == 0 {
        return false;
    }
    weight as f64 / total_samples as f64 * 100.0 >= threshold_pct
}

fn supported_graph(graph: &ProfileGraph, threshold_pct: f64) -> ProfileGraph {
    let total = graph.total_samples;
    let mut nodes = BTreeMap::new();
    for (id, weight) in &graph.nodes {
        if meets_support(*weight, total, threshold_pct) {
            nodes.insert(id.clone(), *weight);
        }
    }
    let mut edges = BTreeMap::new();
    for (pair, weight) in &graph.edges {
        if nodes.contains_key(&pair.0)
            && nodes.contains_key(&pair.1)
            && meets_support(*weight, total, threshold_pct)
        {
            edges.insert(pair.clone(), *weight);
        }
    }
    ProfileGraph {
        nodes,
        edges,
        total_samples: total,
        frames_total: graph.frames_total,
        frames_resolved: graph.frames_resolved,
    }
}

#[derive(Debug, Default)]
struct TopologyDelta {
    symbol_changes: BTreeMap<String, Change>,
    symbol_edges_added: BTreeSet<(String, String)>,
    symbol_edges_removed: BTreeSet<(String, String)>,
}

fn classify_topology(base: &ProfileGraph, target: &ProfileGraph) -> TopologyDelta {
    let base_ids: BTreeSet<&String> = base.nodes.keys().collect();
    let target_ids: BTreeSet<&String> = target.nodes.keys().collect();
    let base_incident = incident_edges(&base.edges);
    let target_incident = incident_edges(&target.edges);

    let mut symbol_changes: BTreeMap<String, Change> = BTreeMap::new();
    for id in target_ids.difference(&base_ids) {
        symbol_changes.insert((*id).clone(), Change::Added);
    }
    for id in base_ids.difference(&target_ids) {
        symbol_changes.insert((*id).clone(), Change::Removed);
    }
    for id in base_ids.intersection(&target_ids) {
        if base_incident.get(id.as_str()) != target_incident.get(id.as_str()) {
            symbol_changes.insert((*id).clone(), Change::Changed);
        }
    }

    let symbol_edges_added = target
        .edges
        .keys()
        .filter(|pair| !base.edges.contains_key(*pair))
        .cloned()
        .collect();
    let symbol_edges_removed = base
        .edges
        .keys()
        .filter(|pair| !target.edges.contains_key(*pair))
        .cloned()
        .collect();

    TopologyDelta {
        symbol_changes,
        symbol_edges_added,
        symbol_edges_removed,
    }
}

fn ignored_deltas(full: &TopologyDelta, supported: &TopologyDelta) -> Option<IgnoredDeltas> {
    let mut ignored = IgnoredDeltas::default();
    for (id, change) in &full.symbol_changes {
        if supported.symbol_changes.get(id) == Some(change) {
            continue;
        }
        match change {
            Change::Added => ignored.symbol_nodes_added += 1,
            Change::Removed => ignored.symbol_nodes_removed += 1,
            Change::Changed => ignored.symbol_nodes_changed += 1,
            Change::Context => {}
        }
    }
    ignored.symbol_edges_added = full
        .symbol_edges_added
        .difference(&supported.symbol_edges_added)
        .count();
    ignored.symbol_edges_removed = full
        .symbol_edges_removed
        .difference(&supported.symbol_edges_removed)
        .count();
    (ignored.total() > 0).then_some(ignored)
}

struct LayerNodePresence {
    rep_symbol: String,
    weight: u64,
    all_test: bool,
    all_stdlib: bool,
}

fn layer_node_presence(
    graph: &ProfileGraph,
    index: &SymbolIndex,
    layer: Layer,
) -> BTreeMap<String, LayerNodePresence> {
    let mut out: BTreeMap<String, LayerNodePresence> = BTreeMap::new();
    for (symbol_id, weight) in &graph.nodes {
        let Some(sym) = index.get(symbol_id) else {
            continue;
        };
        let layer_id = sym.layer_id_borrowed(layer);
        let entry = match out.get_mut(layer_id.as_ref()) {
            Some(entry) => entry,
            None => out
                .entry(layer_id.into_owned())
                .or_insert_with(|| LayerNodePresence {
                    rep_symbol: symbol_id.clone(),
                    weight: 0,
                    all_test: true,
                    all_stdlib: true,
                }),
        };
        if symbol_id < &entry.rep_symbol {
            entry.rep_symbol = symbol_id.clone();
        }
        entry.weight = entry.weight.saturating_add(*weight);
        entry.all_test &= sym.is_test;
        entry.all_stdlib &= sym.stdlib.is_some();
    }
    out
}

fn structural_layer_ids(
    base: &BTreeMap<String, LayerNodePresence>,
    target: &BTreeMap<String, LayerNodePresence>,
) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for id in base.keys().chain(target.keys()) {
        let base_std = base.get(id).map(|p| p.all_stdlib).unwrap_or(true);
        let target_std = target.get(id).map(|p| p.all_stdlib).unwrap_or(true);
        if base_std && target_std {
            ids.insert(id.clone());
        }
    }
    ids
}

fn layer_edges(
    graph: &ProfileGraph,
    index: &SymbolIndex,
    layer: Layer,
) -> BTreeMap<(String, String), u64> {
    let mut out: BTreeMap<(String, String), u64> = BTreeMap::new();
    for ((from, to), weight) in &graph.edges {
        let (Some(from_sym), Some(to_sym)) = (index.get(from), index.get(to)) else {
            continue;
        };
        let from_layer = from_sym.layer_id_borrowed(layer);
        let to_layer = to_sym.layer_id_borrowed(layer);
        if from_layer == to_layer {
            // Rolled-up self-edges are omitted at coarser layers.
            continue;
        }
        add_edge_weight(
            &mut out,
            from_layer.into_owned(),
            to_layer.into_owned(),
            *weight,
        );
    }
    out
}

fn layer_label(sym: &C4Symbol, layer: Layer) -> String {
    match layer {
        Layer::System => sym.system.clone(),
        Layer::Container => format!("{}/{}", sym.system, sym.container),
        Layer::Component => format!("{}/{}/{}", sym.system, sym.container, sym.component),
        Layer::Symbol => sym.qualified_name.clone(),
    }
}

fn coverage_modifier(status: Option<CoverageStatus>) -> f64 {
    match status {
        Some(CoverageStatus::Partial) => 1.25,
        Some(CoverageStatus::Uncovered) => 1.5,
        _ => 1.0,
    }
}

fn compute_node_risk(production_changes: usize, test_changes: usize, modifier: f64) -> NodeRisk {
    let raw = production_changes as f64 / test_changes.max(1) as f64 * modifier;
    let score = (raw * 100.0).round() / 100.0;
    NodeRisk {
        score,
        production_changes,
        test_changes,
        modifier,
    }
}

fn symbol_summary(
    sym: &C4Symbol,
    change: Change,
    weight_base: u64,
    weight_target: u64,
) -> SymbolDeltaSummary {
    SymbolDeltaSummary {
        id: sym.id.clone(),
        name: sym.name.clone(),
        qualified_name: sym.qualified_name.clone(),
        component_id: sym.component_id.clone(),
        file: sym.file.clone(),
        line: sym.line,
        kind: sym.kind.clone(),
        signature: sym.signature.clone(),
        change,
        weight_base,
        weight_target,
        is_test: sym.is_test,
    }
}

fn classify_symbol_coverage(
    covered_lines: u64,
    total_lines: u64,
    covered_functions: Option<u64>,
    total_functions: Option<u64>,
) -> CoverageStatus {
    if total_lines > 0 {
        return CoverageStatus::from_line_counts(covered_lines, total_lines);
    }
    match (covered_functions, total_functions) {
        (Some(covered), Some(total)) if total > 0 => {
            if covered == 0 {
                CoverageStatus::Uncovered
            } else if covered >= total {
                CoverageStatus::Covered
            } else {
                CoverageStatus::Partial
            }
        }
        _ => CoverageStatus::Unknown,
    }
}

/// Attribute one side's LCOV records to ctags symbols by normalized path,
/// ctags start-line range, and function name.
pub fn map_symbol_coverage(
    report: &CoverageReport,
    index: &SymbolIndex,
) -> BTreeMap<String, SymbolCoverage> {
    let mut symbols_by_file: HashMap<&str, Vec<&C4Symbol>> = HashMap::new();
    for sym in index.symbols() {
        symbols_by_file
            .entry(sym.file.as_str())
            .or_default()
            .push(sym);
    }

    let mut attributed_lines: BTreeMap<&str, Vec<(u32, u64)>> = BTreeMap::new();
    let mut attributed_functions: BTreeMap<&str, Vec<u64>> = BTreeMap::new();

    for (file, file_cov) in &report.files {
        let Some(file_symbols) = symbols_by_file.get(file.as_str()) else {
            continue;
        };

        let mut with_lines: Vec<(u32, &str)> = file_symbols
            .iter()
            .filter_map(|sym| sym.line.map(|line| (line, sym.id.as_str())))
            .collect();
        with_lines.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        for (&da_line, &hits) in &file_cov.lines {
            let idx = with_lines.partition_point(|(start, _)| *start <= da_line);
            if idx > 0 {
                let symbol_id = with_lines[idx - 1].1;
                attributed_lines
                    .entry(symbol_id)
                    .or_default()
                    .push((da_line, hits));
            }
        }

        let mut by_qualified: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut by_name: HashMap<&str, Vec<&str>> = HashMap::new();
        for sym in file_symbols {
            by_qualified
                .entry(sym.qualified_name.as_str())
                .or_default()
                .push(sym.id.as_str());
            by_name
                .entry(sym.name.as_str())
                .or_default()
                .push(sym.id.as_str());
        }
        for (function_name, &hits) in &file_cov.functions {
            let exact = by_qualified
                .get(function_name.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let target: Option<&str> = if exact.len() == 1 {
                Some(exact[0])
            } else if exact.is_empty() {
                let unqualified = by_name
                    .get(function_name.as_str())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                if unqualified.len() == 1 {
                    Some(unqualified[0])
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(symbol_id) = target {
                attributed_functions
                    .entry(symbol_id)
                    .or_default()
                    .push(hits);
            }
        }
    }

    let mut out = BTreeMap::new();
    for sym in index.symbols() {
        let lines = attributed_lines
            .get(sym.id.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let functions = attributed_functions
            .get(sym.id.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let total_lines = lines.len() as u64;
        let covered_lines = lines.iter().filter(|(_, hits)| *hits > 0).count() as u64;
        let (covered_functions, total_functions) = if functions.is_empty() {
            (None, None)
        } else {
            (
                Some(functions.iter().filter(|hits| **hits > 0).count() as u64),
                Some(functions.len() as u64),
            )
        };
        let status = classify_symbol_coverage(
            covered_lines,
            total_lines,
            covered_functions,
            total_functions,
        );
        out.insert(
            sym.id.clone(),
            SymbolCoverage {
                status,
                covered_lines,
                total_lines,
                covered_functions,
                total_functions,
            },
        );
    }
    out
}

fn rollup_layer_coverage(
    symbol_coverage: &BTreeMap<String, SymbolCoverage>,
    index: &SymbolIndex,
    layer: Layer,
) -> BTreeMap<String, NodeCoverage> {
    let mut totals: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for sym in index.symbols() {
        let Some(cov) = symbol_coverage.get(&sym.id) else {
            continue;
        };
        let layer_id = sym.layer_id_borrowed(layer);
        let entry = match totals.get_mut(layer_id.as_ref()) {
            Some(entry) => entry,
            None => totals.entry(layer_id.into_owned()).or_insert((0, 0)),
        };
        entry.0 = entry.0.saturating_add(cov.covered_lines);
        entry.1 = entry.1.saturating_add(cov.total_lines);
    }
    totals
        .into_iter()
        .map(|(id, (covered, total))| {
            (
                id,
                NodeCoverage {
                    status: CoverageStatus::from_line_counts(covered, total),
                    covered_lines: covered,
                    total_lines: total,
                },
            )
        })
        .collect()
}

struct SideCoverageData {
    summary: SideCoverageTotals,
    layers: BTreeMap<Layer, BTreeMap<String, NodeCoverage>>,
}

fn build_side_coverage(
    report: Option<&CoverageReport>,
    index: &SymbolIndex,
) -> Option<SideCoverageData> {
    let report = report?;
    let symbol = map_symbol_coverage(report, index);
    let mut layers = BTreeMap::new();
    for layer in Layer::ALL {
        layers.insert(layer, rollup_layer_coverage(&symbol, index, layer));
    }

    let files_with_symbols: BTreeSet<&str> = index.symbols().map(|s| s.file.as_str()).collect();
    let mut covered_lines = 0u64;
    let mut total_lines = 0u64;
    let mut matched_files = 0usize;
    let mut unmatched_files = 0usize;
    for (file, file_cov) in &report.files {
        if files_with_symbols.contains(file.as_str()) {
            matched_files += 1;
        } else {
            unmatched_files += 1;
        }
        for &hits in file_cov.lines.values() {
            total_lines = total_lines.saturating_add(1);
            if hits > 0 {
                covered_lines = covered_lines.saturating_add(1);
            }
        }
    }

    Some(SideCoverageData {
        summary: SideCoverageTotals {
            covered_lines,
            total_lines,
            matched_files,
            unmatched_files,
        },
        layers,
    })
}

struct RawStdlibStats {
    base_members: usize,
    target_members: usize,
    base_libraries: usize,
    target_libraries: usize,
    members: BTreeMap<String, Vec<StdlibMember>>,
}

fn collect_raw_stdlib_stats(
    base_graph: &ProfileGraph,
    base_index: &SymbolIndex,
    target_graph: &ProfileGraph,
    target_index: &SymbolIndex,
) -> RawStdlibStats {
    let mut entries: BTreeMap<(String, String, String, Option<u32>), (u64, u64)> = BTreeMap::new();
    let mut base_libraries = BTreeSet::new();
    let mut target_libraries = BTreeSet::new();
    let mut base_members = 0usize;
    let mut target_members = 0usize;

    for (id, weight) in &base_graph.nodes {
        let Some(sym) = base_index.get(id) else {
            continue;
        };
        let Some(library) = sym.stdlib else {
            continue;
        };
        base_members += 1;
        base_libraries.insert(library.key);
        let key = (
            library.key.to_string(),
            sym.qualified_name.clone(),
            sym.file.clone(),
            sym.line,
        );
        let entry = entries.entry(key).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(*weight);
    }
    for (id, weight) in &target_graph.nodes {
        let Some(sym) = target_index.get(id) else {
            continue;
        };
        let Some(library) = sym.stdlib else {
            continue;
        };
        target_members += 1;
        target_libraries.insert(library.key);
        let key = (
            library.key.to_string(),
            sym.qualified_name.clone(),
            sym.file.clone(),
            sym.line,
        );
        let entry = entries.entry(key).or_insert((0, 0));
        entry.1 = entry.1.saturating_add(*weight);
    }

    let mut members: BTreeMap<String, Vec<StdlibMember>> = BTreeMap::new();
    for ((key, qualified_name, file, line), (weight_base, weight_target)) in entries {
        if weight_base == 0 && weight_target == 0 {
            continue;
        }
        members.entry(key).or_default().push(StdlibMember {
            qualified_name,
            file,
            line,
            weight_base,
            weight_target,
        });
    }
    for list in members.values_mut() {
        list.sort_by(|a, b| {
            let max_a = a.weight_base.max(a.weight_target);
            let max_b = b.weight_base.max(b.weight_target);
            max_b
                .cmp(&max_a)
                .then_with(|| a.qualified_name.cmp(&b.qualified_name))
                .then_with(|| a.file.cmp(&b.file))
                .then_with(|| a.line.cmp(&b.line))
        });
    }

    RawStdlibStats {
        base_members,
        target_members,
        base_libraries: base_libraries.len(),
        target_libraries: target_libraries.len(),
        members,
    }
}

fn derive_edge_coverage(
    from: &str,
    to: &str,
    layer_coverage: &BTreeMap<String, NodeCoverage>,
) -> EdgeCoverage {
    let from_cov = layer_coverage.get(from);
    let to_cov = layer_coverage.get(to);
    let from_status = from_cov
        .map(|c| c.status)
        .unwrap_or(CoverageStatus::Unknown);
    let to_status = to_cov.map(|c| c.status).unwrap_or(CoverageStatus::Unknown);
    let from_has_data = from_cov.map(|c| c.total_lines > 0).unwrap_or(false);
    let to_has_data = to_cov.map(|c| c.total_lines > 0).unwrap_or(false);
    let status = if !from_has_data || !to_has_data {
        CoverageStatus::Unknown
    } else if from_cov.map(|c| c.covered_lines > 0).unwrap_or(false)
        && to_cov.map(|c| c.covered_lines > 0).unwrap_or(false)
    {
        CoverageStatus::Covered
    } else {
        CoverageStatus::Uncovered
    };
    EdgeCoverage {
        status,
        from_status,
        to_status,
    }
}

/// Build the complete profile diff model across all derived C4-inspired layers.
pub fn build_diagram_model(
    base_stacks: &[StackSample],
    target_stacks: &[StackSample],
    base_index: &SymbolIndex,
    target_index: &SymbolIndex,
    inputs: InputLabels,
) -> DiagramModel {
    build_diagram_model_with_defaults(
        base_stacks,
        target_stacks,
        base_index,
        target_index,
        inputs,
        DisplayDefaults::default(),
    )
}

pub fn build_diagram_model_with_defaults(
    base_stacks: &[StackSample],
    target_stacks: &[StackSample],
    base_index: &SymbolIndex,
    target_index: &SymbolIndex,
    inputs: InputLabels,
    defaults: DisplayDefaults,
) -> DiagramModel {
    build_diagram_model_with_coverage(
        base_stacks,
        target_stacks,
        base_index,
        target_index,
        inputs,
        defaults,
        None,
        None,
    )
}

/// Build the profile diff model with optional per-side LCOV coverage reports.
pub fn build_diagram_model_with_coverage(
    base_stacks: &[StackSample],
    target_stacks: &[StackSample],
    base_index: &SymbolIndex,
    target_index: &SymbolIndex,
    inputs: InputLabels,
    defaults: DisplayDefaults,
    base_coverage: Option<&CoverageReport>,
    target_coverage: Option<&CoverageReport>,
) -> DiagramModel {
    let base_resolved = resolve_stacks(base_stacks, base_index);
    let target_resolved = resolve_stacks(target_stacks, target_index);
    build_diagram_model_from_resolved(
        &base_resolved,
        &target_resolved,
        base_index,
        target_index,
        inputs,
        defaults,
        base_coverage,
        target_coverage,
    )
}

pub fn build_diagram_model_from_resolved(
    base_samples: &[ResolvedSample],
    target_samples: &[ResolvedSample],
    base_index: &SymbolIndex,
    target_index: &SymbolIndex,
    inputs: InputLabels,
    defaults: DisplayDefaults,
    base_coverage: Option<&CoverageReport>,
    target_coverage: Option<&CoverageReport>,
) -> DiagramModel {
    let base_raw_graph = build_profile_graph_resolved(base_samples);
    let target_raw_graph = build_profile_graph_resolved(target_samples);

    let base_collapsed = collapse_stdlib_samples(base_samples, base_index);
    let target_collapsed = collapse_stdlib_samples(target_samples, target_index);
    let has_stdlib = base_collapsed.is_some() || target_collapsed.is_some();
    let base_work_samples: &[ResolvedSample] = base_collapsed
        .as_ref()
        .map(|collapsed| collapsed.samples.as_slice())
        .unwrap_or(base_samples);
    let target_work_samples: &[ResolvedSample] = target_collapsed
        .as_ref()
        .map(|collapsed| collapsed.samples.as_slice())
        .unwrap_or(target_samples);
    let base_work_index: &SymbolIndex = base_collapsed
        .as_ref()
        .map(|collapsed| &collapsed.index)
        .unwrap_or(base_index);
    let target_work_index: &SymbolIndex = target_collapsed
        .as_ref()
        .map(|collapsed| &collapsed.index)
        .unwrap_or(target_index);

    let base_graph = build_profile_graph_resolved(base_work_samples);
    let target_graph = build_profile_graph_resolved(target_work_samples);
    let base_supported = supported_graph(&base_graph, defaults.materiality_pct);
    let target_supported = supported_graph(&target_graph, defaults.materiality_pct);
    let full_topology = classify_topology(&base_graph, &target_graph);
    let supported_topology = classify_topology(&base_supported, &target_supported);
    let ignored = ignored_deltas(&full_topology, &supported_topology);
    let base_cov = build_side_coverage(base_coverage, base_work_index);
    let target_cov = build_side_coverage(target_coverage, target_work_index);
    let stdlib_stats = has_stdlib.then(|| {
        collect_raw_stdlib_stats(&base_raw_graph, base_index, &target_raw_graph, target_index)
    });

    // ---- Symbol-level node/edge diff ----
    let mut symbol_deltas: Vec<SymbolDeltaSummary> = Vec::new();
    for (id, change) in &supported_topology.symbol_changes {
        let sym = target_work_index
            .get(id)
            .or_else(|| base_work_index.get(id));
        let Some(sym) = sym else {
            continue;
        };
        symbol_deltas.push(symbol_summary(
            sym,
            *change,
            base_supported.nodes.get(id).copied().unwrap_or(0),
            target_supported.nodes.get(id).copied().unwrap_or(0),
        ));
    }

    let symbol_edge_added = &supported_topology.symbol_edges_added;
    let symbol_edge_removed = &supported_topology.symbol_edges_removed;

    // ---- Per-layer rollups ----
    let mut layers: BTreeMap<Layer, LayerModel> = BTreeMap::new();
    let mut applicable_layers: Vec<Layer> = Vec::new();

    for layer in Layer::ALL {
        let base_layer_nodes = layer_node_presence(&base_supported, base_work_index, layer);
        let target_layer_nodes = layer_node_presence(&target_supported, target_work_index, layer);
        let base_layer_edges = layer_edges(&base_supported, base_work_index, layer);
        let target_layer_edges = layer_edges(&target_supported, target_work_index, layer);
        let structural_ids = structural_layer_ids(&base_layer_nodes, &target_layer_nodes);
        let suppress_structural_edge_coverage =
            matches!(layer, Layer::Symbol | Layer::Component | Layer::Container);

        let mut edges_added: Vec<EdgeDelta> = Vec::new();
        for (pair, weight) in &target_layer_edges {
            if !base_layer_edges.contains_key(pair) {
                let structural_edge = suppress_structural_edge_coverage
                    && (structural_ids.contains(&pair.0) || structural_ids.contains(&pair.1));
                let coverage = if structural_edge {
                    None
                } else {
                    target_cov.as_ref().map(|cov| {
                        let layer_cov = cov.layers.get(&layer).expect("coverage layer exists");
                        derive_edge_coverage(&pair.0, &pair.1, layer_cov)
                    })
                };
                edges_added.push(EdgeDelta {
                    from: pair.0.clone(),
                    to: pair.1.clone(),
                    change: Change::Added,
                    weight_base: 0,
                    weight_target: *weight,
                    coverage,
                });
            }
        }
        let mut edges_removed: Vec<EdgeDelta> = Vec::new();
        for (pair, weight) in &base_layer_edges {
            if !target_layer_edges.contains_key(pair) {
                let structural_edge = suppress_structural_edge_coverage
                    && (structural_ids.contains(&pair.0) || structural_ids.contains(&pair.1));
                let coverage = if structural_edge {
                    None
                } else {
                    base_cov.as_ref().map(|cov| {
                        let layer_cov = cov.layers.get(&layer).expect("coverage layer exists");
                        derive_edge_coverage(&pair.0, &pair.1, layer_cov)
                    })
                };
                edges_removed.push(EdgeDelta {
                    from: pair.0.clone(),
                    to: pair.1.clone(),
                    change: Change::Removed,
                    weight_base: *weight,
                    weight_target: 0,
                    coverage,
                });
            }
        }

        // Descendant symbol deltas grouped by this layer's node ids.
        let mut descendants_by_node: BTreeMap<String, Vec<SymbolDeltaSummary>> = BTreeMap::new();
        if layer != Layer::Symbol {
            for delta in &symbol_deltas {
                let Some(sym) = target_work_index
                    .get(&delta.id)
                    .or_else(|| base_work_index.get(&delta.id))
                else {
                    continue;
                };
                if sym.stdlib.is_some() {
                    continue;
                }
                let node_id = sym.layer_id_borrowed(layer);
                match descendants_by_node.get_mut(node_id.as_ref()) {
                    Some(list) => list.push(delta.clone()),
                    None => {
                        descendants_by_node
                            .entry(node_id.into_owned())
                            .or_default()
                            .push(delta.clone());
                    }
                }
            }
        }

        let mut touched_by_edge: BTreeSet<&str> = BTreeSet::new();
        for e in &edges_added {
            touched_by_edge.insert(e.from.as_str());
            touched_by_edge.insert(e.to.as_str());
        }
        for e in &edges_removed {
            touched_by_edge.insert(e.from.as_str());
            touched_by_edge.insert(e.to.as_str());
        }

        let all_node_ids: BTreeSet<String> = base_layer_nodes
            .keys()
            .chain(target_layer_nodes.keys())
            .cloned()
            .collect();

        let mut nodes: Vec<NodeDelta> = Vec::new();
        for id in all_node_ids {
            let base_present = base_layer_nodes.contains_key(&id);
            let target_present = target_layer_nodes.contains_key(&id);
            let descendants = descendants_by_node.remove(&id).unwrap_or_default();
            let edge_touched = touched_by_edge.contains(id.as_str());

            let change = match (base_present, target_present) {
                (false, true) => Some(Change::Added),
                (true, false) => Some(Change::Removed),
                (true, true) => {
                    if !descendants.is_empty() || edge_touched {
                        Some(Change::Changed)
                    } else {
                        None
                    }
                }
                (false, false) => None,
            };
            let Some(change) = change else {
                continue;
            };

            let structural = structural_ids.contains(&id);
            let rep_symbol_id = if target_present {
                &target_layer_nodes[&id].rep_symbol
            } else {
                &base_layer_nodes[&id].rep_symbol
            };
            let sym = target_work_index
                .get(rep_symbol_id)
                .or_else(|| base_work_index.get(rep_symbol_id));
            let Some(sym) = sym else {
                continue;
            };

            let weight_base = base_layer_nodes.get(&id).map(|v| v.weight).unwrap_or(0);
            let weight_target = target_layer_nodes.get(&id).map(|v| v.weight).unwrap_or(0);
            let is_test = if structural {
                false
            } else if base_present && target_present {
                base_layer_nodes[&id].all_test && target_layer_nodes[&id].all_test
            } else if target_present {
                target_layer_nodes[&id].all_test
            } else {
                base_layer_nodes[&id].all_test
            };
            let (file, line) = match layer {
                Layer::Symbol | Layer::Component => (Some(sym.file.clone()), sym.line),
                _ => (None, None),
            };
            let (kind, signature) = match layer {
                Layer::Symbol => (sym.kind.clone(), sym.signature.clone()),
                _ => (None, None),
            };
            let qualified_name = match layer {
                Layer::Symbol => Some(sym.qualified_name.clone()),
                _ => None,
            };

            let coverage_base = if structural || !base_present {
                None
            } else {
                base_cov
                    .as_ref()
                    .and_then(|cov| cov.layers.get(&layer).and_then(|m| m.get(&id).cloned()))
            };
            let coverage_target = if structural || !target_present {
                None
            } else {
                target_cov
                    .as_ref()
                    .and_then(|cov| cov.layers.get(&layer).and_then(|m| m.get(&id).cloned()))
            };

            let risk = if structural {
                None
            } else {
                let applicable_status = if change == Change::Removed {
                    coverage_base.as_ref()
                } else {
                    coverage_target.as_ref().or(coverage_base.as_ref())
                }
                .map(|cov| cov.status);
                let modifier = coverage_modifier(applicable_status);
                let (production_changes, test_changes) = if layer == Layer::Symbol {
                    if is_test {
                        (0, 1)
                    } else {
                        (1, 0)
                    }
                } else {
                    let test_changes = descendants.iter().filter(|d| d.is_test).count();
                    (descendants.len() - test_changes, test_changes)
                };
                Some(compute_node_risk(
                    production_changes,
                    test_changes,
                    modifier,
                ))
            };

            let stdlib = if structural {
                sym.stdlib.map(|library| {
                    let members = if layer == Layer::Symbol {
                        stdlib_stats
                            .as_ref()
                            .and_then(|stats| stats.members.get(library.key))
                            .cloned()
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    if matches!(layer, Layer::Symbol | Layer::Component) {
                        StdlibNodeInfo {
                            key: library.key.to_string(),
                            label: library.label.to_string(),
                            members,
                        }
                    } else {
                        StdlibNodeInfo {
                            key: "stdlib".to_string(),
                            label: "Standard library".to_string(),
                            members,
                        }
                    }
                })
            } else {
                None
            };

            nodes.push(NodeDelta {
                id: id.clone(),
                change,
                system: sym.system.clone(),
                container: sym.container.clone(),
                component: sym.component.clone(),
                label: layer_label(sym, layer),
                qualified_name,
                file,
                line,
                kind,
                signature,
                weight_base,
                weight_target,
                is_test,
                coverage_base,
                coverage_target,
                risk,
                stdlib,
                descendants: if layer == Layer::Symbol {
                    Vec::new()
                } else {
                    descendants
                },
            });
        }
        // A layer is applicable when it has a structural delta at its own
        // boundary: an added/removed node or an added/removed rolled-up edge.
        // Inherited changed-only ancestor nodes stay in the model for context
        // but do not by themselves force an otherwise empty layer into view.
        let applicable = nodes
            .iter()
            .any(|n| matches!(n.change, Change::Added | Change::Removed))
            || !edges_added.is_empty()
            || !edges_removed.is_empty();
        if applicable {
            applicable_layers.push(layer);
        }

        layers.insert(
            layer,
            LayerModel {
                layer,
                applicable,
                nodes,
                edges_added,
                edges_removed,
            },
        );
    }

    let stdlib_summary = stdlib_stats.as_ref().map(|stats| StdlibSummary {
        base_members: stats.base_members,
        target_members: stats.target_members,
        base_libraries: stats.base_libraries,
        target_libraries: stats.target_libraries,
        base_collapsed_symbols: base_graph.nodes.len(),
        target_collapsed_symbols: target_graph.nodes.len(),
        base_collapsed_edges: base_graph.edges.len(),
        target_collapsed_edges: target_graph.edges.len(),
    });
    let summary = DiagramSummary {
        base_stacks: base_samples.len(),
        target_stacks: target_samples.len(),
        base_samples: base_raw_graph.total_samples,
        target_samples: target_raw_graph.total_samples,
        base_frames: base_raw_graph.frames_total,
        target_frames: target_raw_graph.frames_total,
        base_resolved_frames: base_raw_graph.frames_resolved,
        target_resolved_frames: target_raw_graph.frames_resolved,
        base_ctags_symbols: base_index.len(),
        target_ctags_symbols: target_index.len(),
        base_symbols: base_raw_graph.nodes.len(),
        target_symbols: target_raw_graph.nodes.len(),
        base_edges: base_raw_graph.edges.len(),
        target_edges: target_raw_graph.edges.len(),
        symbol_nodes_added: symbol_deltas
            .iter()
            .filter(|s| s.change == Change::Added)
            .count(),
        symbol_nodes_removed: symbol_deltas
            .iter()
            .filter(|s| s.change == Change::Removed)
            .count(),
        symbol_nodes_changed: symbol_deltas
            .iter()
            .filter(|s| s.change == Change::Changed)
            .count(),
        symbol_edges_added: symbol_edge_added.len(),
        symbol_edges_removed: symbol_edge_removed.len(),
        ignored,
        applicable_layers: applicable_layers.clone(),
        coverage: if base_cov.is_some() || target_cov.is_some() {
            Some(CoverageSummary {
                base: base_cov.as_ref().map(|c| c.summary.clone()),
                target: target_cov.as_ref().map(|c| c.summary.clone()),
            })
        } else {
            None
        },
        stdlib: stdlib_summary,
    };

    DiagramModel {
        schema_version: 1,
        inputs,
        defaults,
        summary,
        applicable_layers,
        layers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctags_input::CtagsTag;

    fn tag(name: &str, path: &str, scope: Option<&str>) -> CtagsTag {
        CtagsTag {
            name: name.to_string(),
            path: path.to_string(),
            line: Some(1),
            kind: Some("function".to_string()),
            scope: scope.map(str::to_string),
            signature: None,
        }
    }

    fn index() -> SymbolIndex {
        SymbolIndex::from_tags(&[
            tag("create_order", "src/api/orders/orders.py", None),
            tag("confirm", "src/api/orders/orders.py", None),
            tag("verify", "src/api/auth/auth.py", None),
            tag("charge", "src/api/auth/auth.py", None),
            tag("run_job", "billing-service/src/jobs/jobs.rs", None),
        ])
    }

    fn labels() -> InputLabels {
        InputLabels {
            base_profile: "base.folded".into(),
            target_profile: "target.folded".into(),
            base_ctags: "base.ctags.json".into(),
            target_ctags: "target.ctags.json".into(),
            ..Default::default()
        }
    }

    fn stack(frames: &[&str], weight: u64) -> StackSample {
        StackSample {
            frames: frames.iter().map(|s| s.to_string()).collect(),
            weight,
        }
    }

    fn model(base: &[StackSample], target: &[StackSample]) -> DiagramModel {
        let idx = index();
        build_diagram_model(base, target, &idx, &idx, labels())
    }

    fn model_with_min_share(
        base: &[StackSample],
        target: &[StackSample],
        min_share: f64,
    ) -> DiagramModel {
        let idx = index();
        build_diagram_model_with_defaults(
            base,
            target,
            &idx,
            &idx,
            labels(),
            DisplayDefaults {
                hide_tests: true,
                materiality_pct: min_share,
            },
        )
    }

    #[test]
    fn collapses_consecutive_duplicates_and_aggregates_weights() {
        let idx = index();
        let graph = build_profile_graph(
            &[stack(&["create_order", "create_order", "verify"], 3)],
            &idx,
        );
        let orders_id = "repo:core:orders::create_order";
        let verify_id = "repo:core:auth::verify";
        assert_eq!(graph.nodes.get(orders_id), Some(&3));
        assert_eq!(graph.nodes.get(verify_id), Some(&3));
        assert_eq!(
            graph
                .edges
                .get(&(orders_id.to_string(), verify_id.to_string())),
            Some(&3)
        );
        assert_eq!(graph.edges.len(), 1);
    }

    #[test]
    fn unresolved_and_ambiguous_frames_are_dropped() {
        let idx = SymbolIndex::from_tags(&[
            tag("run", "src/a/one.py", None),
            tag("run", "src/b/two.py", None),
            tag("unique", "src/api/orders/orders.py", None),
        ]);
        let graph = build_profile_graph(&[stack(&["run", "missing", "unique", "unique"], 4)], &idx);
        assert_eq!(graph.nodes.len(), 1);
        assert!(graph.nodes.contains_key("repo:core:orders::unique"));
        assert!(graph.edges.is_empty());
    }

    #[test]
    fn weight_only_change_produces_no_layers() {
        let m = model(
            &[stack(&["create_order", "verify"], 2)],
            &[stack(&["create_order", "verify"], 9)],
        );
        assert!(m.applicable_layers.is_empty());
        assert!(m.summary.applicable_layers.is_empty());
        assert_eq!(m.summary.base_samples, 2);
        assert_eq!(m.summary.target_samples, 9);
        assert_eq!(m.summary.base_frames, 2);
        assert_eq!(m.summary.target_frames, 2);
        assert_eq!(m.summary.base_resolved_frames, 2);
        assert_eq!(m.summary.target_resolved_frames, 2);
        assert_eq!(m.summary.base_ctags_symbols, 5);
        assert_eq!(m.summary.target_ctags_symbols, 5);
        for layer in Layer::ALL {
            let lm = &m.layers[&layer];
            assert!(!lm.applicable, "layer {layer:?}");
            assert!(lm.nodes.is_empty(), "layer {layer:?}");
            assert!(lm.edges_added.is_empty());
            assert!(lm.edges_removed.is_empty());
        }
    }

    #[test]
    fn low_support_presence_noise_is_ignored_and_does_not_touch_layers() {
        let m = model(
            &[stack(&["create_order", "verify"], 200)],
            &[
                stack(&["create_order", "verify"], 200),
                stack(&["create_order", "confirm"], 1),
            ],
        );
        assert_eq!(m.summary.symbol_nodes_added, 0);
        assert_eq!(m.summary.symbol_nodes_removed, 0);
        assert_eq!(m.summary.symbol_nodes_changed, 0);
        assert_eq!(m.summary.symbol_edges_added, 0);
        assert_eq!(m.summary.symbol_edges_removed, 0);
        assert!(m.applicable_layers.is_empty());
        for layer in Layer::ALL {
            let lm = &m.layers[&layer];
            assert!(!lm.applicable, "layer {layer:?}");
            assert!(lm.nodes.is_empty(), "layer {layer:?}");
            assert!(lm.edges_added.is_empty(), "layer {layer:?}");
            assert!(lm.edges_removed.is_empty(), "layer {layer:?}");
        }
        let ignored = m
            .summary
            .ignored
            .as_ref()
            .expect("low-support deltas recorded");
        assert_eq!(ignored.symbol_nodes_added, 1);
        assert_eq!(ignored.symbol_nodes_removed, 0);
        assert_eq!(ignored.symbol_nodes_changed, 1);
        assert_eq!(ignored.symbol_edges_added, 1);
        assert_eq!(ignored.symbol_edges_removed, 0);
        assert_eq!(m.summary.base_symbols, 2);
        assert_eq!(m.summary.target_symbols, 3);
        assert_eq!(m.summary.base_edges, 1);
        assert_eq!(m.summary.target_edges, 2);

        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["summary"]["ignored"]["symbol_nodes_added"], 1);
        assert_eq!(json["summary"]["ignored"]["symbol_nodes_changed"], 1);
        assert_eq!(json["summary"]["ignored"]["symbol_edges_added"], 1);
        assert_eq!(json["summary"]["symbol_nodes_added"], 0);
    }

    #[test]
    fn supported_topology_changes_remain_deltas_without_ignored() {
        let m = model(
            &[stack(&["create_order", "verify"], 100)],
            &[stack(&["create_order", "run_job"], 100)],
        );
        assert_eq!(m.summary.symbol_nodes_added, 1);
        assert_eq!(m.summary.symbol_nodes_removed, 1);
        assert_eq!(m.summary.symbol_nodes_changed, 1);
        assert_eq!(m.summary.symbol_edges_added, 1);
        assert_eq!(m.summary.symbol_edges_removed, 1);
        assert!(m.summary.ignored.is_none());
        assert!(m.applicable_layers.contains(&Layer::Symbol));

        let symbol = &m.layers[&Layer::Symbol];
        assert!(symbol.nodes.iter().any(|n| {
            n.id == "repo:billing-service:jobs::run_job"
                && n.change == Change::Added
                && n.weight_target == 100
        }));
        assert!(symbol.nodes.iter().any(|n| {
            n.id == "repo:core:auth::verify" && n.change == Change::Removed && n.weight_base == 100
        }));
        let create = symbol
            .nodes
            .iter()
            .find(|n| n.id == "repo:core:orders::create_order")
            .expect("changed create_order");
        assert_eq!(create.change, Change::Changed);
        assert_eq!(create.weight_base, 100);
        assert_eq!(create.weight_target, 100);
        assert!(symbol.edges_added.iter().any(|e| {
            e.from == "repo:core:orders::create_order"
                && e.to == "repo:billing-service:jobs::run_job"
        }));
        assert!(symbol.edges_removed.iter().any(|e| {
            e.from == "repo:core:orders::create_order" && e.to == "repo:core:auth::verify"
        }));

        let json = serde_json::to_string(&m).unwrap();
        assert!(!json.contains("\"ignored\""), "{json}");
    }

    #[test]
    fn min_share_zero_disables_support_gating() {
        let m = model_with_min_share(
            &[stack(&["create_order", "verify"], 200)],
            &[
                stack(&["create_order", "verify"], 200),
                stack(&["create_order", "confirm"], 1),
            ],
            0.0,
        );
        assert_eq!(m.defaults.materiality_pct, 0.0);
        assert_eq!(m.summary.symbol_nodes_added, 1);
        assert_eq!(m.summary.symbol_nodes_removed, 0);
        assert_eq!(m.summary.symbol_nodes_changed, 1);
        assert_eq!(m.summary.symbol_edges_added, 1);
        assert_eq!(m.summary.symbol_edges_removed, 0);
        assert!(m.summary.ignored.is_none());
        assert!(m.applicable_layers.contains(&Layer::Symbol));

        let symbol = &m.layers[&Layer::Symbol];
        assert!(symbol
            .nodes
            .iter()
            .any(|n| n.id == "repo:core:orders::confirm" && n.change == Change::Added));
        assert!(symbol
            .nodes
            .iter()
            .any(|n| n.id == "repo:core:orders::create_order" && n.change == Change::Changed));
        assert!(symbol.edges_added.iter().any(|e| {
            e.from == "repo:core:orders::create_order" && e.to == "repo:core:orders::confirm"
        }));
    }

    #[test]
    fn ignored_field_is_omitted_when_no_low_support_deltas_exist() {
        let m = model(
            &[stack(&["create_order", "verify"], 2)],
            &[stack(&["create_order", "verify"], 5)],
        );
        assert!(m.summary.ignored.is_none());
        let json = serde_json::to_string(&m).unwrap();
        assert!(!json.contains("\"ignored\""), "{json}");
    }

    #[test]
    fn new_cross_component_edge_rolls_up() {
        let m = model(
            &[stack(&["create_order", "verify"], 2)],
            &[stack(&["create_order", "run_job"], 5)],
        );
        let symbol = &m.layers[&Layer::Symbol];
        assert!(symbol.applicable);
        let added_edges: Vec<_> = symbol
            .edges_added
            .iter()
            .map(|e| (e.from.as_str(), e.to.as_str()))
            .collect();
        assert!(added_edges.contains(&(
            "repo:core:orders::create_order",
            "repo:billing-service:jobs::run_job"
        )));
        assert!(symbol.edges_removed.iter().any(
            |e| e.from == "repo:core:orders::create_order" && e.to == "repo:core:auth::verify"
        ));

        let component = &m.layers[&Layer::Component];
        assert!(component.applicable);
        assert!(component
            .edges_added
            .iter()
            .any(|e| e.from == "repo:core:orders" && e.to == "repo:billing-service:jobs"));
        assert!(component
            .nodes
            .iter()
            .any(|n| n.id == "repo:billing-service:jobs" && n.change == Change::Added));
        assert!(component
            .nodes
            .iter()
            .any(|n| n.id == "repo:core:auth" && n.change == Change::Removed));

        let container = &m.layers[&Layer::Container];
        assert!(container.applicable);
        assert!(container
            .edges_added
            .iter()
            .any(|e| e.from == "repo:core" && e.to == "repo:billing-service"));
        assert!(!container
            .edges_removed
            .iter()
            .any(|e| e.from == "repo:core" && e.to == "repo:core"));

        // Everything is in the same system, so system layer has only
        // inherited changed nodes and rolled-up self-edges omitted.
        let system = &m.layers[&Layer::System];
        assert!(!system.applicable);
        assert!(system
            .nodes
            .iter()
            .any(|n| n.id == "repo" && n.change == Change::Changed));
        assert!(m.applicable_layers.contains(&Layer::Container));
        assert!(m.applicable_layers.contains(&Layer::Component));
        assert!(m.applicable_layers.contains(&Layer::Symbol));
        assert!(!m.applicable_layers.contains(&Layer::System));
        assert!(m.applicable_layers.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn isolated_symbol_added_in_existing_component_only_marks_symbol_layer_applicable() {
        let m = model(
            &[stack(&["create_order"], 1)],
            &[stack(&["create_order"], 1), stack(&["confirm"], 1)],
        );
        assert_eq!(m.applicable_layers, vec![Layer::Symbol]);
        let symbol = &m.layers[&Layer::Symbol];
        assert_eq!(symbol.nodes.len(), 1);
        assert_eq!(symbol.nodes[0].id, "repo:core:orders::confirm");
        assert_eq!(symbol.nodes[0].change, Change::Added);

        // Parent propagation is still materialized for inspection at coarser layers.
        let component = &m.layers[&Layer::Component];
        assert!(!component.applicable);
        let comp_node = component
            .nodes
            .iter()
            .find(|n| n.id == "repo:core:orders")
            .unwrap();
        assert_eq!(comp_node.change, Change::Changed);
        assert_eq!(comp_node.descendants.len(), 1);
        assert!(m.layers[&Layer::Container]
            .nodes
            .iter()
            .any(|n| n.id == "repo:core" && n.change == Change::Changed));
        assert!(m.layers[&Layer::System]
            .nodes
            .iter()
            .any(|n| n.id == "repo" && n.change == Change::Changed));
    }

    #[test]
    fn added_symbol_in_new_component_marks_component_layer_applicable() {
        let m = model(
            &[stack(&["create_order"], 1)],
            &[stack(&["create_order"], 1), stack(&["charge"], 1)],
        );
        assert!(m.applicable_layers.contains(&Layer::Component));
        assert!(m.applicable_layers.contains(&Layer::Symbol));
        assert!(!m.applicable_layers.contains(&Layer::Container));
        let component = &m.layers[&Layer::Component];
        assert!(component
            .nodes
            .iter()
            .any(|n| n.id == "repo:core:auth" && n.change == Change::Added));
        assert!(!component.nodes.iter().any(|n| n.id == "repo:core:orders"));
        let container = &m.layers[&Layer::Container];
        assert!(!container.applicable);
        assert!(container
            .nodes
            .iter()
            .any(|n| n.id == "repo:core" && n.change == Change::Changed));
        assert!(m.layers[&Layer::System]
            .nodes
            .iter()
            .any(|n| n.id == "repo" && n.change == Change::Changed));
    }

    #[test]
    fn edge_weights_are_preserved_as_metadata() {
        let m = model(
            &[stack(&["create_order", "verify"], 2)],
            &[
                stack(&["create_order", "verify"], 2),
                stack(&["create_order", "run_job"], 5),
            ],
        );
        let symbol = &m.layers[&Layer::Symbol];
        let added = symbol
            .edges_added
            .iter()
            .find(|e| e.to == "repo:billing-service:jobs::run_job")
            .unwrap();
        assert_eq!(added.weight_base, 0);
        assert_eq!(added.weight_target, 5);
        let component = &m.layers[&Layer::Component];
        let added_comp = component
            .edges_added
            .iter()
            .find(|e| e.to == "repo:billing-service:jobs")
            .unwrap();
        assert_eq!(added_comp.weight_target, 5);
    }

    #[test]
    fn empty_profiles_produce_no_applicable_layers() {
        let m = model(&[], &[]);
        assert!(m.applicable_layers.is_empty());
        assert!(m.layers.values().all(|l| !l.applicable));
        assert_eq!(m.summary.base_symbols, 0);
    }

    fn tag_line(name: &str, path: &str, scope: Option<&str>, line: u32) -> CtagsTag {
        CtagsTag {
            name: name.to_string(),
            path: path.to_string(),
            line: Some(line),
            kind: Some("function".to_string()),
            scope: scope.map(str::to_string),
            signature: None,
        }
    }

    fn build_with_coverage(
        base: &[StackSample],
        target: &[StackSample],
        idx: &SymbolIndex,
        base_coverage: Option<&str>,
        target_coverage: Option<&str>,
    ) -> DiagramModel {
        let base_report = base_coverage.map(|text| {
            crate::coverage_input::parse_lcov(text, crate::util::Side::Base, "base.info").unwrap()
        });
        let target_report = target_coverage.map(|text| {
            crate::coverage_input::parse_lcov(text, crate::util::Side::Target, "target.info")
                .unwrap()
        });
        build_diagram_model_with_coverage(
            base,
            target,
            idx,
            idx,
            labels(),
            DisplayDefaults::default(),
            base_report.as_ref(),
            target_report.as_ref(),
        )
    }

    #[test]
    fn maps_lines_by_range_with_path_normalization_and_ignores_unmatched_files() {
        let idx = SymbolIndex::from_tags(&[
            tag_line("create_order", "src/api/orders/orders.py", None, 3),
            tag_line("confirm", "src/api/orders/orders.py", None, 10),
        ]);
        let report = crate::coverage_input::parse_lcov(
            "\
SF:./src/api/orders/orders.py
DA:4,2
DA:9,0
end_of_record
SF:vendor/other.py
DA:1,5
end_of_record
",
            crate::util::Side::Target,
            "target.info",
        )
        .unwrap();
        let cov = map_symbol_coverage(&report, &idx);
        let create = &cov["repo:core:orders::create_order"];
        assert_eq!(create.status, CoverageStatus::Partial);
        assert_eq!(create.covered_lines, 1);
        assert_eq!(create.total_lines, 2);
        let confirm = &cov["repo:core:orders::confirm"];
        assert_eq!(confirm.status, CoverageStatus::Unknown);
        assert_eq!(confirm.covered_lines, 0);
        assert_eq!(confirm.total_lines, 0);
    }

    #[test]
    fn matches_functions_by_qualified_then_unique_unqualified_name() {
        let idx = SymbolIndex::from_tags(&[
            tag_line(
                "create_order",
                "src/api/orders/orders.py",
                Some("OrderService"),
                3,
            ),
            tag_line("confirm", "src/api/orders/orders.py", None, 10),
            tag_line("run", "src/api/orders/orders.py", Some("A"), 20),
            tag_line("run", "src/api/orders/orders.py", Some("B"), 30),
        ]);
        let report = crate::coverage_input::parse_lcov(
            "\
SF:src/api/orders/orders.py
FNDA:1,OrderService::create_order
FNDA:2,confirm
FNDA:3,run
end_of_record
",
            crate::util::Side::Target,
            "target.info",
        )
        .unwrap();
        let cov = map_symbol_coverage(&report, &idx);
        let by_name = |name: &str, scope: Option<&str>| {
            idx.symbols()
                .find(|s| s.name == name && s.scope.as_deref() == scope)
                .unwrap()
        };
        let create = &cov[&by_name("create_order", Some("OrderService")).id];
        assert_eq!(create.status, CoverageStatus::Covered);
        assert_eq!(create.covered_functions, Some(1));
        assert_eq!(create.total_functions, Some(1));
        let confirm = &cov[&by_name("confirm", None).id];
        assert_eq!(confirm.status, CoverageStatus::Covered);
        assert_eq!(confirm.covered_functions, Some(1));
        assert_eq!(confirm.total_functions, Some(1));
        let run_a = &cov[&by_name("run", Some("A")).id];
        let run_b = &cov[&by_name("run", Some("B")).id];
        assert_eq!(run_a.status, CoverageStatus::Unknown);
        assert_eq!(run_a.total_functions, None);
        assert_eq!(run_b.status, CoverageStatus::Unknown);
    }

    #[test]
    fn classifies_symbols_and_rolls_up_nodes_per_layer() {
        let idx = SymbolIndex::from_tags(&[
            tag_line("create_order", "src/api/orders/orders.py", None, 3),
            tag_line("confirm", "src/api/orders/orders.py", None, 10),
            tag_line("run_job", "billing-service/src/jobs/jobs.rs", None, 4),
        ]);
        let target_report = crate::coverage_input::parse_lcov(
            "\
SF:src/api/orders/orders.py
DA:4,1
DA:5,1
DA:11,1
DA:12,0
end_of_record
",
            crate::util::Side::Target,
            "target.info",
        )
        .unwrap();
        let sym_cov = map_symbol_coverage(&target_report, &idx);
        let orders_sym = idx.symbols().find(|s| s.name == "create_order").unwrap();
        assert_eq!(sym_cov[&orders_sym.id].status, CoverageStatus::Covered);
        assert_eq!(sym_cov[&orders_sym.id].covered_lines, 2);
        assert_eq!(sym_cov[&orders_sym.id].total_lines, 2);
        let confirm_sym = idx.symbols().find(|s| s.name == "confirm").unwrap();
        assert_eq!(sym_cov[&confirm_sym.id].status, CoverageStatus::Partial);
        let job_sym = idx.symbols().find(|s| s.name == "run_job").unwrap();
        assert_eq!(sym_cov[&job_sym.id].status, CoverageStatus::Unknown);

        let target_stacks = [
            stack(&["create_order", "confirm"], 1),
            stack(&["run_job"], 1),
        ];
        let m = build_with_coverage(
            &[],
            &target_stacks,
            &idx,
            None,
            Some(
                "\
SF:src/api/orders/orders.py
DA:4,1
DA:5,1
DA:11,1
DA:12,0
end_of_record
",
            ),
        );
        let component = &m.layers[&Layer::Component];
        let orders_node = component
            .nodes
            .iter()
            .find(|n| n.id == "repo:core:orders")
            .unwrap();
        let orders_cov = orders_node.coverage_target.as_ref().unwrap();
        assert_eq!(orders_cov.status, CoverageStatus::Partial);
        assert_eq!(orders_cov.covered_lines, 3);
        assert_eq!(orders_cov.total_lines, 4);
        assert!(orders_node.coverage_base.is_none());

        let jobs_node = component
            .nodes
            .iter()
            .find(|n| n.id == "repo:billing-service:jobs")
            .unwrap();
        let jobs_cov = jobs_node.coverage_target.as_ref().unwrap();
        assert_eq!(jobs_cov.status, CoverageStatus::Unknown);
        assert_eq!(jobs_cov.covered_lines, 0);
        assert_eq!(jobs_cov.total_lines, 0);

        let container = &m.layers[&Layer::Container];
        let core_container = container
            .nodes
            .iter()
            .find(|n| n.id == "repo:core")
            .unwrap();
        assert_eq!(
            core_container.coverage_target.as_ref().unwrap().status,
            CoverageStatus::Partial
        );

        let summary_cov = m.summary.coverage.as_ref().unwrap();
        let target_totals = summary_cov.target.as_ref().unwrap();
        assert_eq!(target_totals.covered_lines, 3);
        assert_eq!(target_totals.total_lines, 4);
        assert_eq!(target_totals.matched_files, 1);
        assert_eq!(target_totals.unmatched_files, 0);

        // Removed base container with zero hits is uncovered on the base side.
        let base_stacks = [stack(&["create_order", "confirm"], 1)];
        let removed = build_with_coverage(
            &base_stacks,
            &[],
            &idx,
            Some(
                "\
SF:src/api/orders/orders.py
DA:4,0
DA:5,0
DA:11,0
DA:12,0
end_of_record
",
            ),
            None,
        );
        let base_container = removed.layers[&Layer::Container]
            .nodes
            .iter()
            .find(|n| n.id == "repo:core")
            .unwrap();
        let base_cov = base_container.coverage_base.as_ref().unwrap();
        assert_eq!(base_cov.status, CoverageStatus::Uncovered);
        assert_eq!(base_cov.covered_lines, 0);
        assert_eq!(base_cov.total_lines, 4);
        assert!(base_container.coverage_target.is_none());
    }

    #[test]
    fn derives_edge_coverage_from_applicable_side_endpoints() {
        let idx = SymbolIndex::from_tags(&[
            tag_line("a", "src/a.py", None, 1),
            tag_line("b", "src/b.py", None, 1),
            tag_line("c", "src/c.py", None, 1),
            tag_line("d", "src/d.py", None, 1),
        ]);
        let base_stacks = [stack(&["a", "b"], 1)];
        let target_stacks = [stack(&["a", "c"], 1), stack(&["a", "d"], 1)];
        let m = build_with_coverage(
            &base_stacks,
            &target_stacks,
            &idx,
            Some(
                "\
SF:src/a.py
DA:2,1
end_of_record
SF:src/b.py
DA:2,0
end_of_record
",
            ),
            Some(
                "\
SF:src/a.py
DA:2,1
end_of_record
SF:src/c.py
DA:2,1
end_of_record
",
            ),
        );
        let symbol = &m.layers[&Layer::Symbol];
        let added_ac = symbol
            .edges_added
            .iter()
            .find(|e| e.from == "repo:core:a::a" && e.to == "repo:core:c::c")
            .unwrap();
        let cov_ac = added_ac.coverage.as_ref().unwrap();
        assert_eq!(cov_ac.status, CoverageStatus::Covered);
        assert_eq!(cov_ac.from_status, CoverageStatus::Covered);
        assert_eq!(cov_ac.to_status, CoverageStatus::Covered);

        let added_ad = symbol
            .edges_added
            .iter()
            .find(|e| e.from == "repo:core:a::a" && e.to == "repo:core:d::d")
            .unwrap();
        let cov_ad = added_ad.coverage.as_ref().unwrap();
        assert_eq!(cov_ad.status, CoverageStatus::Unknown);
        assert_eq!(cov_ad.from_status, CoverageStatus::Covered);
        assert_eq!(cov_ad.to_status, CoverageStatus::Unknown);

        let removed_ab = symbol
            .edges_removed
            .iter()
            .find(|e| e.from == "repo:core:a::a" && e.to == "repo:core:b::b")
            .unwrap();
        let cov_ab = removed_ab.coverage.as_ref().unwrap();
        assert_eq!(cov_ab.status, CoverageStatus::Uncovered);
        assert_eq!(cov_ab.from_status, CoverageStatus::Covered);
        assert_eq!(cov_ab.to_status, CoverageStatus::Uncovered);
    }

    #[test]
    fn model_without_coverage_serializes_no_coverage_keys() {
        let m = model(
            &[stack(&["create_order", "verify"], 2)],
            &[stack(&["create_order", "run_job"], 5)],
        );
        let json = serde_json::to_string(&m).unwrap();
        assert!(!json.contains("coverage"), "{json}");
        assert!(!json.contains("coverage_base"), "{json}");
        assert!(!json.contains("coverage_target"), "{json}");
        for layer_model in m.layers.values() {
            for node in &layer_model.nodes {
                assert_eq!(node.risk.as_ref().unwrap().modifier, 1.0);
            }
        }
    }

    #[test]
    fn risk_formula_and_modifier_values() {
        assert_eq!(coverage_modifier(None), 1.0);
        assert_eq!(coverage_modifier(Some(CoverageStatus::Covered)), 1.0);
        assert_eq!(coverage_modifier(Some(CoverageStatus::Unknown)), 1.0);
        assert_eq!(coverage_modifier(Some(CoverageStatus::Partial)), 1.25);
        assert_eq!(coverage_modifier(Some(CoverageStatus::Uncovered)), 1.5);
        let cases = [
            (3, 1, 1.0, 3.0, 3, 1, 1.0),
            (3, 1, 1.25, 3.75, 3, 1, 1.25),
            (2, 0, 1.0, 2.0, 2, 0, 1.0),
            (0, 2, 1.5, 0.0, 0, 2, 1.5),
            (2, 3, 1.0, 0.67, 2, 3, 1.0),
            (2, 3, 1.25, 0.83, 2, 3, 1.25),
            (1, 3, 1.0, 0.33, 1, 3, 1.0),
        ];
        for (production, test, modifier, score, p, t, m) in cases {
            let risk = compute_node_risk(production, test, modifier);
            assert_eq!(
                risk,
                NodeRisk {
                    score,
                    production_changes: p,
                    test_changes: t,
                    modifier: m,
                },
                "case p={production} t={test} m={modifier}"
            );
        }
    }

    #[test]
    fn risk_counts_symbols_and_rolls_up_with_partial_coverage() {
        let idx = SymbolIndex::from_tags(&[
            tag_line(
                "create_order",
                "src/api/orders/orders.py",
                Some("OrderService"),
                1,
            ),
            tag_line(
                "test_create",
                "src/api/orders/orders.py",
                Some("OrderService::tests"),
                10,
            ),
        ]);
        let target = [stack(&["create_order", "test_create"], 1)];
        let m = build_with_coverage(
            &[],
            &target,
            &idx,
            None,
            Some(
                "\
SF:src/api/orders/orders.py
DA:2,1
DA:11,0
end_of_record
",
            ),
        );

        let component = &m.layers[&Layer::Component];
        let node = component
            .nodes
            .iter()
            .find(|n| n.id == "repo:core:OrderService")
            .unwrap();
        assert_eq!(
            node.risk,
            Some(NodeRisk {
                score: 1.25,
                production_changes: 1,
                test_changes: 1,
                modifier: 1.25,
            })
        );

        let symbol = &m.layers[&Layer::Symbol];
        let production = symbol.nodes.iter().find(|n| !n.is_test).unwrap();
        assert_eq!(production.risk.as_ref().unwrap().production_changes, 1);
        assert_eq!(production.risk.as_ref().unwrap().test_changes, 0);
        assert_eq!(production.risk.as_ref().unwrap().modifier, 1.0);
        assert_eq!(production.risk.as_ref().unwrap().score, 1.0);
        let test_node = symbol.nodes.iter().find(|n| n.is_test).unwrap();
        assert_eq!(test_node.risk.as_ref().unwrap().production_changes, 0);
        assert_eq!(test_node.risk.as_ref().unwrap().test_changes, 1);
        assert_eq!(test_node.risk.as_ref().unwrap().modifier, 1.5);
        assert_eq!(test_node.risk.as_ref().unwrap().score, 0.0);

        let json = serde_json::to_value(&m).unwrap();
        let component_json = json["layers"]["component"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "repo:core:OrderService")
            .unwrap();
        assert_eq!(component_json["risk"]["score"], 1.25);
        assert_eq!(component_json["risk"]["production_changes"], 1);
        assert_eq!(component_json["risk"]["test_changes"], 1);
        assert_eq!(component_json["risk"]["modifier"], 1.25);
    }

    fn changed_node_model(base_cov: Option<&str>, target_cov: Option<&str>) -> DiagramModel {
        let idx = SymbolIndex::from_tags(&[
            tag_line("create_order", "src/api/orders/orders.py", None, 3),
            tag_line("confirm", "src/api/orders/orders.py", None, 10),
        ]);
        build_with_coverage(
            &[stack(&["create_order"], 1)],
            &[stack(&["create_order", "confirm"], 1)],
            &idx,
            base_cov,
            target_cov,
        )
    }

    fn changed_create_order(m: &DiagramModel) -> &NodeDelta {
        m.layers[&Layer::Symbol]
            .nodes
            .iter()
            .find(|n| n.id == "repo:core:orders::create_order")
            .unwrap()
    }

    #[test]
    fn changed_node_falls_back_to_base_coverage_only_when_target_absent() {
        let base_cov = "\
SF:src/api/orders/orders.py
DA:4,1
DA:5,0
DA:11,0
end_of_record
";
        let base_only = changed_node_model(Some(base_cov), None);
        let node = changed_create_order(&base_only);
        assert_eq!(node.change, Change::Changed);
        assert_eq!(node.risk.as_ref().unwrap().modifier, 1.25);
        assert_eq!(node.risk.as_ref().unwrap().score, 1.25);

        let target_unknown = changed_node_model(
            Some(base_cov),
            Some(
                "\
SF:unmatched.py
DA:1,1
end_of_record
",
            ),
        );
        let node = changed_create_order(&target_unknown);
        assert_eq!(
            node.coverage_target.as_ref().unwrap().status,
            CoverageStatus::Unknown
        );
        assert_eq!(node.risk.as_ref().unwrap().modifier, 1.0);
        assert_eq!(node.risk.as_ref().unwrap().score, 1.0);
    }

    #[test]
    fn removed_node_uses_base_coverage_modifier() {
        let idx = SymbolIndex::from_tags(&[tag_line(
            "create_order",
            "src/api/orders/orders.py",
            None,
            3,
        )]);
        let m = build_with_coverage(
            &[stack(&["create_order"], 1)],
            &[],
            &idx,
            Some(
                "\
SF:src/api/orders/orders.py
DA:4,0
end_of_record
",
            ),
            None,
        );
        let node = m.layers[&Layer::Symbol]
            .nodes
            .iter()
            .find(|n| n.id == "repo:core:orders::create_order")
            .unwrap();
        assert_eq!(node.change, Change::Removed);
        assert_eq!(node.risk.as_ref().unwrap().modifier, 1.5);
        assert_eq!(node.risk.as_ref().unwrap().score, 1.5);
    }

    fn rust_index() -> SymbolIndex {
        SymbolIndex::from_tags(&[
            tag_line("app_entry", "src/app.rs", None, 1),
            tag_line("app_callback", "src/app.rs", None, 20),
            tag_line("confirm", "src/app.rs", None, 40),
            tag_line("read", "library/std/src/fs.rs", Some("std::fs"), 1),
            tag_line("write", "library/std/src/fs.rs", Some("std::fs"), 50),
            tag_line("write", "library/core/src/fmt.rs", Some("core::fmt"), 1),
        ])
    }

    fn rust_model(base: &[StackSample], target: &[StackSample]) -> DiagramModel {
        let idx = rust_index();
        build_diagram_model(base, target, &idx, &idx, labels())
    }

    #[test]
    fn stdlib_internal_churn_collapses_and_raw_summary_stays_observed() {
        let m = rust_model(
            &[stack(&["app_entry", "std::fs::read"], 100)],
            &[stack(&["app_entry", "std::fs::write"], 100)],
        );
        assert!(m.applicable_layers.is_empty());
        assert_eq!(m.summary.symbol_nodes_added, 0);
        assert_eq!(m.summary.symbol_nodes_removed, 0);
        assert_eq!(m.summary.symbol_nodes_changed, 0);
        assert_eq!(m.summary.symbol_edges_added, 0);
        assert_eq!(m.summary.symbol_edges_removed, 0);
        assert_eq!(m.summary.base_symbols, 2);
        assert_eq!(m.summary.target_symbols, 2);
        assert_eq!(m.summary.base_edges, 1);
        assert_eq!(m.summary.target_edges, 1);
        assert_eq!(m.summary.base_frames, 2);
        assert_eq!(m.summary.target_frames, 2);
        assert_eq!(m.summary.base_resolved_frames, 2);
        assert_eq!(m.summary.target_resolved_frames, 2);
        assert_eq!(m.summary.base_ctags_symbols, 6);
        assert_eq!(m.summary.target_ctags_symbols, 6);

        let stdlib = m.summary.stdlib.as_ref().expect("raw stdlib summary");
        assert_eq!(stdlib.base_members, 1);
        assert_eq!(stdlib.target_members, 1);
        assert_eq!(stdlib.base_libraries, 1);
        assert_eq!(stdlib.target_libraries, 1);
        assert_eq!(stdlib.base_collapsed_symbols, 2);
        assert_eq!(stdlib.target_collapsed_symbols, 2);
        assert_eq!(stdlib.base_collapsed_edges, 1);
        assert_eq!(stdlib.target_collapsed_edges, 1);
    }

    #[test]
    fn stdlib_callback_keeps_app_std_app_path() {
        let m = rust_model(
            &[stack(&["app_entry", "app_callback"], 10)],
            &[stack(&["app_entry", "std::fs::read", "app_callback"], 10)],
        );
        let symbol = &m.layers[&Layer::Symbol];
        let synth = "repo:stdlib:rust_std::rust_std";
        let added: Vec<_> = symbol
            .edges_added
            .iter()
            .map(|e| (e.from.as_str(), e.to.as_str()))
            .collect();
        assert!(added.contains(&("repo:core:app::app_entry", synth)));
        assert!(added.contains(&(synth, "repo:core:app::app_callback")));
        assert!(
            symbol
                .edges_removed
                .iter()
                .any(|e| e.from == "repo:core:app::app_entry"
                    && e.to == "repo:core:app::app_callback")
        );
    }

    #[test]
    fn stdlib_family_weight_counts_samples_and_members_carry_weights() {
        let m = rust_model(
            &[],
            &[
                stack(&["std::fs::read", "std::fs::write"], 5),
                stack(&["std::fs::read"], 3),
            ],
        );
        let synth = "repo:stdlib:rust_std::rust_std";
        let node = m.layers[&Layer::Symbol]
            .nodes
            .iter()
            .find(|n| n.id == synth)
            .expect("synthetic stdlib node");
        assert_eq!(node.change, Change::Added);
        assert_eq!(
            node.weight_target, 8,
            "family weight is per sample, not per member"
        );
        assert_eq!(node.qualified_name.as_deref(), Some("rust_std"));
        assert_eq!(node.label, "rust_std");
        assert_eq!(node.kind.as_deref(), Some("stdlib"));
        assert_eq!(node.file.as_deref(), Some("stdlib/rust_std"));
        assert_eq!(node.line, None);
        assert!(!node.is_test);

        let info = node.stdlib.as_ref().expect("stdlib node info");
        assert_eq!(info.key, "rust_std");
        assert_eq!(info.label, "Rust std");
        assert_eq!(info.members.len(), 2);
        assert_eq!(info.members[0].qualified_name, "std::fs::read");
        assert_eq!(info.members[0].file, "library/std/src/fs.rs");
        assert_eq!(info.members[0].line, Some(1));
        assert_eq!(info.members[0].weight_base, 0);
        assert_eq!(info.members[0].weight_target, 8);
        assert_eq!(info.members[1].qualified_name, "std::fs::write");
        assert_eq!(info.members[1].weight_base, 0);
        assert_eq!(info.members[1].weight_target, 5);
        assert!(m.layers[&Layer::Symbol].edges_added.is_empty());

        let stdlib = m.summary.stdlib.as_ref().unwrap();
        assert_eq!(stdlib.target_members, 2);
        assert_eq!(stdlib.target_libraries, 1);
        assert_eq!(stdlib.target_collapsed_symbols, 1);
        assert_eq!(stdlib.target_collapsed_edges, 0);

        let component = m.layers[&Layer::Component]
            .nodes
            .iter()
            .find(|n| n.id == "repo:stdlib:rust_std")
            .expect("stdlib component node");
        let component_info = component.stdlib.as_ref().expect("component stdlib info");
        assert_eq!(component_info.key, "rust_std");
        assert_eq!(component_info.label, "Rust std");
        assert!(component_info.members.is_empty());

        let container = m.layers[&Layer::Container]
            .nodes
            .iter()
            .find(|n| n.id == "repo:stdlib")
            .expect("stdlib container node");
        let container_info = container.stdlib.as_ref().expect("container stdlib info");
        assert_eq!(container_info.key, "stdlib");
        assert_eq!(container_info.label, "Standard library");
        assert!(container_info.members.is_empty());
    }

    #[test]
    fn min_share_uses_collapsed_stdlib_weights() {
        let idx = rust_index();
        let m = build_diagram_model_with_defaults(
            &[stack(&["app_entry"], 100)],
            &[
                stack(&["app_entry"], 90),
                stack(&["std::fs::read"], 5),
                stack(&["std::fs::write"], 5),
            ],
            &idx,
            &idx,
            labels(),
            DisplayDefaults {
                hide_tests: true,
                materiality_pct: 6.0,
            },
        );
        let synth = "repo:stdlib:rust_std::rust_std";
        let node = m.layers[&Layer::Symbol]
            .nodes
            .iter()
            .find(|n| n.id == synth)
            .expect("collapsed family passes 6% support");
        assert_eq!(node.change, Change::Added);
        assert_eq!(node.weight_target, 10);
    }

    #[test]
    fn stdlib_nodes_are_structural_without_risk_or_coverage() {
        let idx = rust_index();
        let target_cov = "\
SF:src/app.rs
DA:2,1
end_of_record
";
        let m = build_with_coverage(
            &[stack(&["app_entry"], 100)],
            &[
                stack(&["app_entry"], 90),
                stack(&["confirm"], 10),
                stack(&["app_entry", "std::fs::read"], 10),
                stack(&["app_entry", "core::fmt::write"], 10),
            ],
            &idx,
            None,
            Some(target_cov),
        );

        let synth = "repo:stdlib:rust_std::rust_std";
        let symbol = m.layers[&Layer::Symbol]
            .nodes
            .iter()
            .find(|n| n.id == synth)
            .expect("stdlib symbol node");
        assert_eq!(symbol.change, Change::Added);
        assert_eq!(symbol.risk, None);
        assert!(symbol.coverage_base.is_none());
        assert!(symbol.coverage_target.is_none());
        assert!(!symbol.is_test);
        assert_eq!(
            symbol.stdlib.as_ref().unwrap().members.len(),
            1,
            "raw member list attached to symbol node"
        );

        let component = m.layers[&Layer::Component]
            .nodes
            .iter()
            .find(|n| n.id == "repo:stdlib:rust_std")
            .expect("stdlib component node");
        assert_eq!(component.risk, None);
        assert!(component.coverage_target.is_none());
        assert!(component.descendants.is_empty());
        assert!(component.stdlib.is_some());

        let container = m.layers[&Layer::Container]
            .nodes
            .iter()
            .find(|n| n.id == "repo:stdlib")
            .expect("stdlib container node");
        assert_eq!(container.risk, None);
        assert!(container.coverage_target.is_none());
        assert!(container.descendants.is_empty());
        assert_eq!(
            container.stdlib.as_ref().unwrap().label,
            "Standard library",
            "container aggregates multiple std libraries"
        );

        let system = m.layers[&Layer::System]
            .nodes
            .iter()
            .find(|n| n.id == "repo")
            .expect("mixed system node");
        assert!(
            system.stdlib.is_none(),
            "mixed system node stays non-structural"
        );
        assert_eq!(system.descendants.len(), 2);
        assert!(system.descendants.iter().all(|d| d.id != synth));
        assert_eq!(system.descendants[0].id, "repo:core:app::app_entry");
        assert_eq!(system.descendants[1].id, "repo:core:app::confirm");
        assert_eq!(
            system.risk.as_ref().unwrap().production_changes,
            2,
            "risk counts project-only descendants"
        );
        assert!(system.coverage_target.is_some());

        let symbol_edge = m.layers[&Layer::Symbol]
            .edges_added
            .iter()
            .find(|e| e.from == "repo:core:app::app_entry" && e.to == synth)
            .expect("edge into stdlib");
        assert!(symbol_edge.coverage.is_none());
        let component_edge = m.layers[&Layer::Component]
            .edges_added
            .iter()
            .find(|e| e.from == "repo:core:app" && e.to == "repo:stdlib:rust_std")
            .expect("component edge into stdlib");
        assert!(component_edge.coverage.is_none());
        let container_edge = m.layers[&Layer::Container]
            .edges_added
            .iter()
            .find(|e| e.from == "repo:core" && e.to == "repo:stdlib")
            .expect("container edge into stdlib");
        assert!(container_edge.coverage.is_none());

        let json = serde_json::to_value(&m).unwrap();
        let symbol_json = json["layers"]["symbol"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == synth)
            .unwrap();
        assert!(symbol_json.get("risk").is_none());
        assert!(symbol_json.get("coverage_target").is_none());
        assert_eq!(symbol_json["stdlib"]["key"], "rust_std");
        assert_eq!(symbol_json["stdlib"]["label"], "Rust std");
        assert_eq!(
            symbol_json["stdlib"]["members"][0]["qualified_name"],
            "std::fs::read"
        );
    }

    #[test]
    fn legacy_node_without_risk_deserializes_none() {
        let m = model(
            &[stack(&["create_order", "verify"], 2)],
            &[stack(&["create_order", "run_job"], 5)],
        );
        let json = serde_json::to_value(&m).unwrap();
        let mut node_json = json["layers"]["symbol"]["nodes"][0].clone();
        assert!(node_json.get("risk").is_some());
        node_json.as_object_mut().unwrap().remove("risk");
        let node: NodeDelta = serde_json::from_value(node_json).unwrap();
        assert_eq!(node.risk, None);
    }
}
