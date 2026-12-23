"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const C4 = require("../../src/diagram/common.js");
require("../../src/diagram/text.js");
require("../../src/diagram/metrics.js");
require("../../src/diagram/confidence.js");

function model(extra) {
  return Object.assign({
    inputs: {},
    summary: { base_samples: 1000, target_samples: 1000 }
  }, extra || {});
}

test("count-like formats use samples and timed or arbitrary formats use weight", () => {
  assert.equal(C4.countWeightsAvailable({}), true);
  assert.equal(C4.countWeightsAvailable({ base_format: "folded", target_format: "cpuprofile" }), true);
  assert.equal(C4.countWeightsAvailable({ base_format: "jfr-json", target_format: "folded" }), true);
  assert.equal(C4.countWeightsAvailable({ base_format: "speedscope" }), false);
  assert.equal(C4.countWeightsAvailable({ target_format: "pprof" }), false);
  assert.equal(C4.countWeightsAvailable({ base_format: "perf-script" }), false);
  assert.equal(C4.weightUnit({}), "samples");
  assert.equal(C4.weightUnit({ base_format: "speedscope" }), "weight");
});

test("edgeWeightLabel shows the applicable-side weight with its unit", () => {
  const added = { from: "a", to: "b", change: "added", added: true, weight_base: 0, weight_target: 1007 };
  assert.equal(C4.edgeWeightLabel(added, {}), "1,007 samples");
  assert.equal(C4.edgeWeightLabel(added, { base_format: "speedscope" }), "1,007 weight");
  const removed = { from: "a", to: "b", change: "removed", added: false, weight_base: 500, weight_target: 0 };
  assert.equal(C4.edgeWeightLabel(removed, {}), "500 samples");
  assert.equal(C4.edgeWeightLabel(removed, { target_format: "speedscope" }), "500 weight");
});

test("coverageDetail shows status, line counts, and percentage together", () => {
  assert.equal(C4.coverageDetail({ status: "covered", covered_lines: 28, total_lines: 28 }), "covered · 28/28 lines (100%)");
  assert.equal(C4.coverageDetail({ status: "partial", covered_lines: 77, total_lines: 90 }), "partial · 77/90 lines (86%)");
  assert.equal(C4.coverageDetail(null), "unknown");
  assert.equal(C4.coverageDetail({ status: "unknown", covered_lines: 0, total_lines: 0 }), "unknown · no matching line coverage");
});

test("edgeCoverageText labels endpoint-derived coverage with known and unknown wording", () => {
  const edge = {
    from: "a",
    to: "b",
    change: "added",
    coverage: { status: "covered", from_status: "partial", to_status: "covered" }
  };
  const fromCov = { status: "partial", covered_lines: 77, total_lines: 90 };
  const toCov = { status: "covered", covered_lines: 28, total_lines: 28 };
  assert.equal(
    C4.edgeCoverageText(edge, fromCov, toCov),
    "derived from endpoints · from partial (77/90 lines), to covered (28/28 lines) · edge status covered"
  );
  const unknownEdge = {
    from: "a",
    to: "b",
    change: "added",
    coverage: { status: "unknown", from_status: "unknown", to_status: "unknown" }
  };
  assert.equal(
    C4.edgeCoverageText(unknownEdge, null, null),
    "derived from endpoints · from unknown (no matching line coverage), to unknown (no matching line coverage) · edge status unknown"
  );
  assert.equal(C4.edgeCoverageText({ from: "a", to: "b", change: "added" }), "derived from endpoints · endpoint coverage unknown");
});

test("nodeMetricRows gives context and residual explicit rows without weight or sampling interval", () => {
  const m = model();
  const context = {
    id: "sys:cont:comp::@@context",
    label: "ctx",
    qualified_name: "Ctx::call",
    change: "context",
    is_context: true,
    system: "sys",
    container: "cont",
    component: "comp",
    file: "src/ctx.rs",
    line: 12,
    weight_base: 0,
    weight_target: 0
  };
  const ctxRows = C4.nodeMetricRows(context, { layer: "symbol", baseSamples: 1000, targetSamples: 1000 }, m);
  const ctxLabels = ctxRows.map((r) => r.label);
  assert.ok(ctxLabels.includes("Identity"));
  assert.ok(ctxLabels.includes("Status"));
  assert.ok(ctxLabels.includes("Hierarchy path"));
  assert.ok(ctxLabels.includes("Source"));
  assert.ok(!ctxLabels.includes("Weight and share"));
  assert.ok(!ctxLabels.includes("Sampling interval"));
  assert.equal(ctxRows.find((r) => r.label === "Source").value, "src/ctx.rs:12");

  const residual = {
    kind: "residual",
    id: "\u0000residual:sys:cont",
    groupId: "sys:cont",
    label: "2 minor deltas",
    system: "sys",
    container: "cont",
    component: "comp",
    suppressedNodeCount: 1,
    suppressedEdgeCount: 1,
    summedSharePct: 0.4,
    nodeSharePct: 0.2,
    edgeSharePct: 0.2,
    added: 1,
    removed: 0,
    changed: 0,
    edgesAdded: 1,
    edgesRemoved: 0
  };
  const resRows = C4.nodeMetricRows(residual, { layer: "symbol", baseSamples: 1000, targetSamples: 1000 }, m);
  const resLabels = resRows.map((r) => r.label);
  assert.ok(resLabels.includes("Group"));
  assert.ok(resLabels.includes("Suppressed node deltas"));
  assert.ok(resLabels.includes("Suppressed edge deltas"));
  assert.ok(resLabels.includes("Summed share"));
  assert.ok(!resLabels.includes("Weight and share"));
  assert.ok(!resLabels.includes("Sampling interval"));
});

test("nodeMetricRows gives structured weight, sampling, coverage, and risk rows", () => {
  const m = model({
    inputs: { base_format: "folded" },
    summary: { base_samples: 53866, target_samples: 53872, coverage: {} }
  });
  const node = {
    id: "sys:cont:comp::HubTelemetryCollector::collect",
    label: "HubTelemetryCollector::collect",
    qualified_name: "HubTelemetryCollector::collect",
    change: "added",
    system: "sys",
    container: "cont",
    component: "comp",
    file: "src/diagnostics.rs",
    line: 645,
    kind: "function",
    weight_base: 0,
    weight_target: 1066,
    coverage_target: { status: "partial", covered_lines: 77, total_lines: 90 },
    risk: { score: 1, production_changes: 1, test_changes: 0, modifier: 1.25 }
  };
  const rows = C4.nodeMetricRows(node, { layer: "symbol", baseSamples: 53866, targetSamples: 53872 }, m);
  const byLabel = new Map(rows.map((r) => [r.label, r.value]));
  assert.equal(byLabel.get("Source"), "src/diagnostics.rs:645");
  assert.ok(byLabel.get("Weight and share").includes("+1,066 samples"));
  assert.equal(byLabel.get("Sampling interval"), "+1.98 pp (95% approx. +1.86 to +2.10)");
  assert.equal(byLabel.get("Coverage"), "partial · 77/90 lines (86%)");
  assert.ok(byLabel.get("Risk").startsWith("1.00 · 1 production change"));
});

test("nodeMetricRows renders stdlib rows and omits coverage, source, kind, signature, and risk", () => {
  const m = model({
    inputs: { base_format: "folded" },
    summary: { base_samples: 100, target_samples: 100, coverage: {} }
  });
  const node = {
    id: "sys:stdlib:rust_std::rust_std",
    label: "rust_std",
    qualified_name: "rust_std",
    change: "added",
    system: "sys",
    container: "stdlib",
    component: "rust_std",
    file: "stdlib/rust_std",
    line: null,
    kind: "stdlib",
    signature: null,
    is_test: false,
    weight_base: 0,
    weight_target: 10,
    coverage_target: { status: "covered", covered_lines: 1, total_lines: 1 },
    risk: { score: 1, production_changes: 1, test_changes: 0, modifier: 1.0 },
    stdlib: {
      key: "rust_std",
      label: "Rust std",
      members: [
        { qualified_name: "std::fs::read", file: "library/std/src/fs.rs", line: 3, weight_base: 0, weight_target: 10 },
        { qualified_name: "std::fs::write", file: "library/std/src/fs.rs", line: 9, weight_base: 0, weight_target: 2 }
      ]
    }
  };
  const rows = C4.nodeMetricRows(node, { layer: "symbol", baseSamples: 100, targetSamples: 100 }, m);
  const byLabel = new Map(rows.map((r) => [r.label, r.value]));
  assert.equal(byLabel.get("Identity"), "rust_std");
  assert.equal(byLabel.get("ID"), node.id);
  assert.equal(byLabel.get("Status"), "added");
  assert.equal(byLabel.get("Hierarchy path"), "sys / stdlib / rust_std");
  assert.equal(byLabel.get("Stdlib"), "Rust std");
  assert.equal(byLabel.get("Collapsed std symbols"), "2");
  assert.ok(byLabel.get("Weight and share").includes("+10 samples"));
  assert.ok(byLabel.get("Sampling interval").length > 0);
  for (const omitted of ["Kind", "Signature", "Source", "Coverage", "Risk"]) {
    assert.ok(!byLabel.has(omitted), "unexpected row " + omitted);
  }

  const aggregate = Object.assign({}, node, {
    id: "sys:stdlib:rust_std",
    qualified_name: null,
    label: "sys/stdlib/rust_std",
    stdlib: { key: "rust_std", label: "Rust std" }
  });
  const aggRows = C4.nodeMetricRows(aggregate, { layer: "component", baseSamples: 100, targetSamples: 100 }, m);
  const aggLabels = aggRows.map((r) => r.label);
  assert.ok(aggLabels.includes("Stdlib"));
  assert.ok(!aggLabels.includes("Collapsed std symbols"));
});

test("edgeMetricRows shows endpoint identities, coverage, and suppression as separate rows", () => {
  const m = model({
    inputs: { base_format: "folded" },
    summary: { base_samples: 1000, target_samples: 1000, coverage: {} }
  });
  const fromNode = {
    id: "sys:cont:comp::from",
    qualified_name: "From::call",
    system: "sys",
    container: "cont",
    component: "comp",
    file: "src/from.rs",
    line: 10,
    coverage_target: { status: "partial", covered_lines: 77, total_lines: 90 }
  };
  const toNode = {
    id: "sys:cont:comp::to",
    qualified_name: "To::call",
    system: "sys",
    container: "cont",
    component: "comp",
    file: "src/to.rs",
    line: 20,
    coverage_target: { status: "covered", covered_lines: 9, total_lines: 9 }
  };
  const edge = {
    from: fromNode.id,
    to: toNode.id,
    change: "added",
    added: true,
    weight_base: 0,
    weight_target: 25,
    suppressed: true,
    coverage: { status: "covered", from_status: "partial", to_status: "covered" }
  };
  const rows = C4.edgeMetricRows(edge, { layer: "symbol", baseSamples: 1000, targetSamples: 1000 }, m, [fromNode, toNode]);
  const byLabel = new Map(rows.map((r) => [r.label, r.value]));
  assert.equal(byLabel.get("From"), "From::call");
  assert.equal(byLabel.get("From ID"), fromNode.id);
  assert.equal(byLabel.get("To"), "To::call");
  assert.equal(byLabel.get("To ID"), toNode.id);
  assert.equal(byLabel.get("From hierarchy path"), "sys / cont / comp");
  assert.equal(byLabel.get("From source"), "src/from.rs:10");
  assert.equal(byLabel.get("To source"), "src/to.rs:20");
  assert.ok(byLabel.get("Weight and share").includes("25 samples"));
  assert.equal(byLabel.get("Coverage"), "derived from endpoints · from partial (77/90 lines), to covered (9/9 lines) · edge status covered");
  assert.equal(byLabel.get("Suppression"), "Suppressed");
  assert.ok(rows.every((r) => !String(r.value).includes("suppressed · coverage unknown")));
});

test("edgeMetricRows omits coverage for structural edges without an edge coverage record", () => {
  const m = model({ summary: { base_samples: 1000, target_samples: 1000, coverage: {} } });
  const fromNode = {
    id: "sys:core:app::run",
    qualified_name: "run",
    file: "src/app.rs",
    coverage_target: { status: "covered", covered_lines: 9, total_lines: 9 }
  };
  const toNode = {
    id: "sys:stdlib:rust_std::rust_std",
    qualified_name: "rust_std",
    file: "stdlib/rust_std",
    stdlib: { key: "rust_std", label: "Rust std" }
  };
  const edge = {
    from: fromNode.id,
    to: toNode.id,
    change: "added",
    added: true,
    weight_base: 0,
    weight_target: 25
  };
  const rows = C4.edgeMetricRows(edge, { layer: "symbol", baseSamples: 1000, targetSamples: 1000 }, m, [fromNode, toNode]);
  assert.ok(!rows.some((r) => r.label === "Coverage"));
});

test("edgeMetricRows marks unknown endpoint coverage in a separate coverage row", () => {
  const m = model({ summary: { base_samples: 1000, target_samples: 1000, coverage: {} } });
  const fromNode = { id: "sys:cont:comp::from", file: "src/from.rs" };
  const toNode = { id: "sys:cont:comp::to", file: "src/to.rs" };
  const edge = {
    from: fromNode.id,
    to: toNode.id,
    change: "removed",
    added: false,
    weight_base: 12,
    weight_target: 0,
    suppressed: true,
    coverage: { status: "unknown", from_status: "unknown", to_status: "unknown" }
  };
  const rows = C4.edgeMetricRows(edge, { layer: "symbol", baseSamples: 1000, targetSamples: 1000 }, m, [fromNode, toNode]);
  const byLabel = new Map(rows.map((r) => [r.label, r.value]));
  assert.equal(byLabel.get("Suppression"), "Suppressed");
  assert.ok(byLabel.get("Coverage").includes("unknown (no matching line coverage)"));
  assert.ok(!byLabel.get("Coverage").toLowerCase().includes("suppressed"));
});
