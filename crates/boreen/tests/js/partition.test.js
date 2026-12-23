"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const C4 = require("../../src/diagram/common.js");
require("../../src/diagram/partition.js");

const ctx = { baseSamples: 1000, targetSamples: 1000 };

function node(id, change, wb, wt, extra) {
  return Object.assign({
    id: id,
    change: change,
    system: "sys",
    container: "cont",
    component: id.split(":")[2] || "comp",
    label: id,
    qualified_name: id,
    file: "src/a.rs",
    line: 1,
    kind: "function",
    signature: null,
    weight_base: wb,
    weight_target: wt,
    is_test: false,
    descendants: []
  }, extra || {});
}

function edge(from, to, added, wb, wt) {
  return {
    from: from,
    to: to,
    change: added ? "added" : "removed",
    weight_base: wb,
    weight_target: wt
  };
}

function baseState(extra) {
  return Object.assign({
    layer: "symbol",
    focus: "",
    hideTests: false,
    coverageOnly: false,
    materialOnly: true,
    materialityPct: 1,
    topN: 0,
    minEdgeWeight: 0,
    promotedNodes: new Set(),
    promotedEdges: new Set(),
    selected: null,
    selectedEdge: null
  }, extra || {});
}

test("edge materiality suppresses tiny edges and keeps endpoints of material edges", () => {
  const a = "sys:cont:comp::a";
  const b = "sys:cont:comp::b";
  const c = "sys:cont:comp::c";
  const d = "sys:cont:comp::d";
  const layer = {
    layer: "symbol",
    nodes: [node(a, "changed", 20, 20), node(b, "changed", 1, 1), node(c, "added", 0, 30), node(d, "changed", 0, 2)],
    edges_added: [edge(a, b, true, 0, 1), edge(c, d, true, 0, 25)],
    edges_removed: []
  };
  const p = C4.partitionLayer(layer, baseState({ topN: 0 }), ctx);
  const ids = new Set(p.nodes.map((n) => n.id));
  assert.ok(ids.has(a));
  assert.ok(!ids.has(b), "endpoint of a suppressed edge stays hidden when its own share is below the threshold");
  assert.ok(ids.has(c));
  assert.ok(ids.has(d), "endpoint of a material edge stays visible");
  assert.equal(p.materialEdges.length, 1);
  assert.equal(p.residualNodes.length, 1);
  assert.equal(p.residualNodes[0].suppressedEdgeCount, 1);
  assert.equal(p.residualNodes[0].suppressedNodeCount, 1);
});

test("materiality disabled excludes nothing and creates no residuals", () => {
  const a = "sys:cont:comp::a";
  const b = "sys:cont:comp::b";
  const layer = {
    layer: "symbol",
    nodes: [node(a, "changed", 1, 1), node(b, "changed", 1, 1)],
    edges_added: [edge(a, b, true, 0, 1)],
    edges_removed: []
  };
  const p = C4.partitionLayer(layer, baseState({ materialOnly: false }), ctx);
  assert.equal(p.nodes.length, 2);
  assert.equal(p.materialEdges.length, 1);
  assert.equal(p.residualNodes.length, 0);
});

test("residuals group by container and edge deltas join the source endpoint group", () => {
  const a = "sys:c1:comp::a";
  const b = "sys:c2:comp::b";
  const layer = {
    layer: "symbol",
    nodes: [node(a, "changed", 1, 1), node(b, "changed", 1, 1)],
    edges_added: [edge(a, b, true, 0, 1)],
    edges_removed: []
  };
  const p = C4.partitionLayer(layer, baseState(), ctx);
  const groups = p.residualNodes.map((r) => r.groupId);
  assert.deepEqual(groups, ["sys:c1", "sys:c2"]);
  const c1 = p.residualNodes[0];
  assert.equal(c1.suppressedNodeCount, 1);
  assert.equal(c1.suppressedEdgeCount, 1);
  assert.equal(c1.edgesAdded, 1);
  assert.equal(p.residualNodes[1].suppressedNodeCount, 1);
  assert.equal(p.residualNodes[1].suppressedEdgeCount, 0);
  assert.equal(c1.system, "sys");
  assert.equal(c1.container, "c1");
  assert.equal(c1.component, "");
  assert.ok(c1.id.startsWith("\u0000residual:"));
});

test("component layer residuals group by container and carry change counts", () => {
  const a = "sys:cont:compA";
  const b = "sys:cont:compB";
  const layer = {
    layer: "component",
    nodes: [node(a, "changed", 1, 1), node(b, "added", 0, 1)],
    edges_added: [edge(a, b, true, 0, 1)],
    edges_removed: [edge(b, a, false, 1, 0)]
  };
  const p = C4.partitionLayer(layer, baseState({ layer: "component" }), ctx);
  assert.equal(p.residualNodes.length, 1);
  const r = p.residualNodes[0];
  assert.equal(r.groupId, "sys:cont");
  assert.equal(r.added, 1);
  assert.equal(r.changed, 1);
  assert.equal(r.edgesAdded, 1);
  assert.equal(r.edgesRemoved, 1);
});

test("top-N keeps endpoints of kept material edges and always keeps residuals", () => {
  const nodes = [];
  const edges = [];
  for (let i = 0; i < 7; i++) {
    nodes.push(node("sys:cont:comp::n" + i, "changed", i === 0 ? 50 : 5, i === 0 ? 50 : 5));
  }
  const top = nodes[0].id;
  const low1 = "sys:cont:comp::n1";
  const low2 = "sys:cont:comp::n2";
  edges.push(edge(top, low1, true, 0, 30));
  edges.push(edge(low1, low2, true, 0, 12));
  const layer = {
    layer: "symbol",
    nodes: nodes,
    edges_added: edges,
    edges_removed: [edge(top, "sys:cont:comp::n3", false, 4, 0)]
  };
  const p = C4.partitionLayer(layer, baseState({ topN: 2 }), ctx);
  assert.equal(p.topFiltered, true);
  const regular = p.nodes.filter((n) => n.kind !== "residual");
  const residuals = p.nodes.filter((n) => n.kind === "residual");
  assert.equal(residuals.length, 1, "residual survives top-N");
  const ids = new Set(regular.map((n) => n.id));
  assert.ok(ids.has(top));
  assert.ok(ids.has(low1), "endpoint of an edge touching a kept node is pulled in");
  assert.ok(ids.has(low2), "endpoint of the kept low1 edge is pulled in");
  assert.ok(!ids.has("sys:cont:comp::n6"), "material node outside the cap is dropped");
  assert.equal(p.materialEdges.length, 2);
});

test("top-N drops edges whose endpoints both fall below the cap", () => {
  const layer = {
    layer: "symbol",
    nodes: [node("sys:cont:comp::top", "changed", 50, 90), node("sys:cont:comp::a", "changed", 5, 5), node("sys:cont:comp::b", "changed", 5, 5)],
    edges_added: [edge("sys:cont:comp::a", "sys:cont:comp::b", true, 0, 10)],
    edges_removed: []
  };
  const p = C4.partitionLayer(layer, baseState({ topN: 1 }), ctx);
  assert.equal(p.materialEdges.length, 0);
  const ids = p.nodes.map((n) => n.id);
  assert.deepEqual(ids, ["sys:cont:comp::top"]);
});

test("min edge weight runs before top-N and affects incident weight", () => {
  const layer = {
    layer: "symbol",
    nodes: [node("sys:cont:comp::a", "changed", 30, 30), node("sys:cont:comp::b", "changed", 25, 25), node("sys:cont:comp::c", "changed", 20, 20)],
    edges_added: [edge("sys:cont:comp::c", "sys:cont:comp::a", true, 0, 12), edge("sys:cont:comp::b", "sys:cont:comp::a", true, 0, 20)],
    edges_removed: []
  };
  const p1 = C4.partitionLayer(layer, baseState({ topN: 1 }), ctx);
  const p2 = C4.partitionLayer(layer, baseState({ topN: 1, minEdgeWeight: 15 }), ctx);
  assert.equal(p1.edges.length, 2);
  assert.equal(p2.edges.length, 1);
  assert.equal(p2.edges[0].from, "sys:cont:comp::b");
});

test("promoted items exempt materiality and row caps but not hide-tests or coverage", () => {
  const a = "sys:cont:comp::a";
  const b = "sys:cont:comp::b";
  const tinyKey = a + "\u0000" + b;
  const layer = {
    layer: "symbol",
    nodes: [node(a, "changed", 1, 1), node(b, "changed", 1, 1, { is_test: true })],
    edges_added: [edge(a, b, true, 0, 1)],
    edges_removed: []
  };
  const promoted = C4.partitionLayer(layer, baseState({ promotedNodes: [a], promotedEdges: [tinyKey], topN: 1 }), ctx);
  assert.ok(promoted.nodes.some((n) => n.id === b), "promoted edge and endpoints are drawn");
  assert.equal(promoted.residualNodes.length, 0, "promoted items leave the residual");
  const hidden = C4.partitionLayer(layer, baseState({ hideTests: true, promotedNodes: [a], promotedEdges: [tinyKey] }), ctx);
  assert.ok(!hidden.edges.some((e) => C4.edgeKey(e) === tinyKey), "hide-tests still wins over promotion");
});

test("coverage filter hides covered endpoints and re-adds a context node when an edge remains", () => {
  const a = node("sys:cont:comp::a", "changed", 20, 20, { coverage_target: { status: "uncovered", covered_lines: 0, total_lines: 2 } });
  const b = node("sys:cont:comp::b", "changed", 20, 20, {
    coverage_target: { status: "covered", covered_lines: 2, total_lines: 2 },
    risk: { score: 1.0, production_changes: 1, test_changes: 0, modifier: 1.0 }
  });
  const layer = {
    layer: "symbol",
    nodes: [a, b],
    edges_added: [Object.assign(edge(a.id, b.id, true, 0, 25), { coverage: { status: "uncovered", from_status: "uncovered", to_status: "covered" } })],
    edges_removed: []
  };
  const p = C4.partitionLayer(layer, baseState({ coverageOnly: true }), ctx);
  assert.equal(p.nodes.some((n) => n.id === a.id), true);
  const ctxNode = p.nodes.find((n) => n.id === b.id);
  assert.ok(ctxNode, "missing covered endpoint is added back for the drawn edge");
  assert.equal(ctxNode.is_context, true);
  assert.ok(ctxNode.risk, "raw-derived context node keeps the raw risk object");
  assert.equal(C4.riskLabel(ctxNode), null, "context nodes display no risk label");
});

test("focus filters before residual grouping", () => {
  const inFocus = "sys:cont:comp::a";
  const outFocus = "sys:other:comp::b";
  const layer = {
    layer: "symbol",
    nodes: [node(inFocus, "changed", 1, 1), node(outFocus, "changed", 1, 1)],
    edges_added: [edge(inFocus, outFocus, true, 0, 1)],
    edges_removed: []
  };
  const p = C4.partitionLayer(layer, baseState({ focus: "sys:cont" }), ctx);
  assert.equal(p.residualNodes.length, 1);
  assert.equal(p.residualNodes[0].suppressedNodeCount, 1);
  assert.equal(p.residualNodes[0].suppressedEdgeCount, 0);
});

test("file filter keeps nodes in selected files and edges between them", () => {
  const a = "sys:cont:comp::a";
  const b = "sys:cont:comp::b";
  const c = "sys:cont:comp::c";
  const layer = {
    layer: "symbol",
    nodes: [
      node(a, "changed", 20, 20, { file: "src/a.rs" }),
      node(b, "changed", 20, 20, { file: "src/a.rs" }),
      node(c, "changed", 20, 20, { file: "src/c.rs" })
    ],
    edges_added: [edge(a, b, true, 0, 10), edge(a, c, true, 0, 10)],
    edges_removed: []
  };
  const state = baseState({ materialOnly: false, fileFilter: ["src/a.rs"] });
  const p = C4.partitionLayer(layer, state, ctx);
  assert.deepEqual(p.nodes.map((n) => n.id), [a, b]);
  assert.deepEqual(p.edges.map(C4.edgeKey), [C4.edgeKey({ from: a, to: b })]);
  const ledger = C4.hiddenLedger(layer, state, ctx, { partition: p });
  const entry = ledger.entries.find((e) => e.reason === "file-filter");
  assert.equal(entry.nodeCount, 1);
  assert.equal(entry.edgeCount, 1);
  assert.equal(entry.reveal.action, "clear-file-filter");
  assert.equal(ledger.accounting.reconcileNodes, true);
  assert.equal(ledger.accounting.reconcileEdges, true);
});

test("summaries and label selection are pure and deterministic", () => {
  const layer = {
    layer: "symbol",
    nodes: [
      node("sys:cont:comp::a", "changed", 30, 30),
      node("sys:cont:comp::b", "changed", 1, 1),
      node("sys:cont:comp::c", "changed", 1, 1)
    ],
    edges_added: [edge("sys:cont:comp::a", "sys:cont:comp::b", true, 0, 1), edge("sys:cont:comp::b", "sys:cont:comp::c", true, 0, 1)],
    edges_removed: [edge("sys:cont:comp::a", "sys:cont:comp::c", false, 1, 0)]
  };
  const p = C4.partitionLayer(layer, baseState(), ctx);
  const s = C4.summarizeLayer(p);
  assert.equal(s.edgesAdded, 0);
  assert.equal(s.foldedEdges, 3);
  assert.equal(s.residualCount, 1);

  const edges = [];
  for (let i = 0; i < 30; i++) edges.push(Object.assign(edge("a" + i, "b" + i, true, 0, i), {}));
  const selected = C4.edgeKey(edges[0]);
  const labelled = C4.selectLabelledEdges(edges, selected, ctx, 10);
  assert.equal(labelled.size, 11);
  assert.ok(labelled.has(selected));
  assert.ok(labelled.has(C4.edgeKey(edges[29])));
  assert.ok(!labelled.has(C4.edgeKey(edges[10])));
});

test("label selection breaks ties by source then target", () => {
  const edges = [
    edge("z", "b", true, 0, 10),
    edge("a", "z", true, 0, 10),
    edge("a", "b", true, 0, 10),
    edge("a", "c", true, 0, 10)
  ];
  const labelled = C4.selectLabelledEdges(edges, null, ctx, 2);
  assert.ok(labelled.has(C4.edgeKey(edges[2])));
  assert.ok(labelled.has(C4.edgeKey(edges[3])));
});

test("defaultFilterState restores model defaults for every defaulted control", () => {
  const symbolDefaults = C4.defaultFilterState({ hide_tests: true, materiality_pct: 1.0 }, "symbol");
  assert.deepEqual(symbolDefaults, {
    hideTests: true,
    materialOnly: true,
    materialityPct: 1.0,
    coverageOnly: false,
    minEdgeWeight: 0,
    topN: 40,
    nodeKinds: { added: true, changed: true, removed: true },
    edgeKinds: { added: true, removed: true }
  });
  const containerDefaults = C4.defaultFilterState({ hide_tests: false, materiality_pct: 0 }, "container");
  assert.deepEqual(containerDefaults, {
    hideTests: false,
    materialOnly: false,
    materialityPct: 0,
    coverageOnly: false,
    minEdgeWeight: 0,
    topN: 0,
    nodeKinds: { added: true, changed: true, removed: true },
    edgeKinds: { added: true, removed: true }
  });
  const next = C4.defaultFilterState({ hide_tests: true, materiality_pct: 1.0 }, "symbol");
  assert.notEqual(next.nodeKinds, symbolDefaults.nodeKinds, "kind maps must be fresh copies for Reset");
  assert.notEqual(next.edgeKinds, symbolDefaults.edgeKinds, "edge kind maps must be fresh copies for Reset");
});

test("hiddenTestSummary counts symbol test deltas and largest max-side share ignoring focus", () => {
  const fixtureCtx = { baseSamples: 53866, targetSamples: 53872 };
  const nodes = [];
  nodes.push(node("sys:cont:comp::tests::largest", "changed", 10243, 10137, {
    is_test: true,
    qualified_name: "tests::test_stuck_hub_is_force_killed_and_ports_reaped"
  }));
  for (let i = 0; i < 91; i++) {
    nodes.push(node("sys:cont:comp::test_" + i, "changed", 1, 1, { is_test: true }));
  }
  for (let i = 0; i < 97; i++) {
    nodes.push(node("sys:cont:comp::prod_" + i, "changed", 50, 50));
  }
  const layer = { layer: "symbol", nodes: nodes, edges_added: [], edges_removed: [] };
  const summary = C4.hiddenTestSummary(layer, baseState({ hideTests: true }), fixtureCtx);
  assert.equal(summary.count, 92);
  assert.equal(summary.largestMaxSharePct.toFixed(2), "19.02");
  assert.equal(summary.largestLabel, "tests::test_stuck_hub_is_force_killed_and_ports_reaped");

  const focused = C4.hiddenTestSummary(layer, baseState({ hideTests: true, focus: "sys:other" }), fixtureCtx);
  assert.deepEqual(focused, summary, "focus does not change hidden-test accounting");
  const included = C4.hiddenTestSummary(layer, baseState({ hideTests: false }), fixtureCtx);
  assert.deepEqual(included, summary, "hideTests state does not change the hidden-test corpus");
});

test("hiddenTestSummary applies the coverage filter and returns zero when no tests exist", () => {
  const a = node("sys:cont:comp::test_a", "changed", 10, 10, {
    is_test: true,
    coverage_target: { status: "uncovered", covered_lines: 0, total_lines: 2 }
  });
  const b = node("sys:cont:comp::test_b", "changed", 20, 20, {
    is_test: true,
    coverage_target: { status: "covered", covered_lines: 2, total_lines: 2 }
  });
  const layer = { layer: "symbol", nodes: [a, b], edges_added: [], edges_removed: [] };
  const filtered = C4.hiddenTestSummary(layer, baseState({ coverageOnly: true }), ctx);
  assert.equal(filtered.count, 1);
  assert.equal(filtered.largestLabel, a.label);
  const none = C4.hiddenTestSummary({
    layer: "symbol",
    nodes: [node("sys:cont:comp::prod", "changed", 1, 1)],
    edges_added: [],
    edges_removed: []
  }, baseState({ hideTests: true }), ctx);
  assert.equal(none.count, 0);
  assert.equal(none.largestMaxSharePct, 0);
});

test("filteredSymbolNodes and filteredSymbolEdges drop hidden tests and covered items", () => {  const prod = node("sys:cont:comp::prod", "changed", 50, 50, {
    coverage_target: { status: "partial", covered_lines: 1, total_lines: 2 }
  });
  const coveredProd = node("sys:cont:comp::prod_cov", "changed", 30, 30, {
    coverage_target: { status: "covered", covered_lines: 2, total_lines: 2 }
  });
  const testNode = node("sys:cont:comp::test_one", "changed", 20, 20, {
    is_test: true,
    coverage_target: { status: "uncovered", covered_lines: 0, total_lines: 2 }
  });
  const layer = {
    layer: "symbol",
    nodes: [prod, coveredProd, testNode],
    edges_added: [
      Object.assign(edge(prod.id, testNode.id, true, 0, 10), { coverage: { status: "uncovered" } }),
      Object.assign(edge(prod.id, coveredProd.id, true, 0, 12), { coverage: { status: "covered" } })
    ],
    edges_removed: [
      Object.assign(edge(testNode.id, coveredProd.id, false, 5, 0), { coverage: { status: "uncovered" } })
    ]
  };
  const hidden = { hideTests: true, coverageOnly: false };
  assert.deepEqual(C4.filteredSymbolNodes(layer, hidden).map((n) => n.id), [prod.id, coveredProd.id]);
  const hiddenEdges = C4.filteredSymbolEdges(layer, hidden);
  assert.equal(hiddenEdges.length, 1);
  assert.equal(hiddenEdges[0].from, prod.id);
  assert.equal(hiddenEdges[0].to, coveredProd.id);

  const coverage = { hideTests: false, coverageOnly: true };
  assert.deepEqual(C4.filteredSymbolNodes(layer, coverage).map((n) => n.id), [prod.id, testNode.id]);
  const coverageEdges = C4.filteredSymbolEdges(layer, coverage);
  assert.equal(coverageEdges.length, 2);
  assert.ok(coverageEdges.every((e) => e.coverage.status === "uncovered"));
});

test("change-kind filters hide nodes and edges independently and keep context endpoints", () => {
  const a = "sys:cont:comp::a";
  const b = "sys:cont:comp::b";
  const c = "sys:cont:comp::c";
  const d = "sys:cont:comp::d";
  const layer = {
    layer: "symbol",
    nodes: [
      node(a, "added", 20, 20),
      node(b, "changed", 20, 20),
      node(c, "removed", 20, 20),
      node(d, "changed", 20, 20)
    ],
    edges_added: [edge(a, b, true, 0, 20)],
    edges_removed: [edge(c, d, false, 20, 0)]
  };
  const state = baseState({
    materialOnly: false,
    topN: 0,
    nodeKinds: { added: true, changed: false, removed: true },
    edgeKinds: { added: true, removed: true }
  });
  const p = C4.partitionLayer(layer, state, ctx);
  const deltaIds = p.nodes.filter((n) => !n.is_context).map((n) => n.id);
  assert.deepEqual(deltaIds, [a, c]);
  assert.equal(p.edges.length, 2, "edge kinds stay independent of node kinds");
  assert.equal(p.nodes.find((n) => n.id === b).is_context, true);
  assert.equal(p.counts.materialNodeCount, 2);
  assert.equal(p.counts.contextNodeCount, 2);
  assert.deepEqual(C4.filteredSymbolNodes(layer, state).map((n) => n.id), [a, c]);

  const noAddedEdges = C4.partitionLayer(layer, baseState({
    materialOnly: false,
    nodeKinds: { added: true, changed: true, removed: true },
    edgeKinds: { added: false, removed: true }
  }), ctx);
  assert.equal(noAddedEdges.edges.length, 1);
  assert.equal(noAddedEdges.edges[0].added, false);
  assert.equal(noAddedEdges.counts.materialNodeCount, 4);
});

test("top-N keeps an enabled edge whose endpoints are hidden by node-kind filters", () => {
  const top = "sys:cont:comp::top";
  const top2 = "sys:cont:comp::top2";
  const hiddenA = "sys:cont:comp::hidden_a";
  const hiddenB = "sys:cont:comp::hidden_b";
  const layer = {
    layer: "symbol",
    nodes: [
      node(top, "added", 40, 40),
      node(top2, "added", 30, 30),
      node(hiddenA, "changed", 10, 10),
      node(hiddenB, "changed", 10, 10)
    ],
    edges_added: [edge(hiddenA, hiddenB, true, 0, 20)],
    edges_removed: []
  };
  const state = baseState({
    materialOnly: false,
    topN: 1,
    nodeKinds: { added: true, changed: false, removed: true }
  });
  const p = C4.partitionLayer(layer, state, ctx);
  assert.equal(p.topFiltered, true);
  assert.equal(p.edges.length, 1, "top-N must not drop an edge whose endpoints are only node-kind hidden");
  assert.equal(p.nodes.find((n) => n.id === hiddenA).is_context, true);
  assert.equal(p.nodes.find((n) => n.id === hiddenB).is_context, true);
  assert.equal(p.counts.materialNodeCount, 1);
  assert.equal(p.counts.contextNodeCount, 2);
});

test("hiddenLedger reports distinct reasons, largest shares, and reconciling counts", () => {
  const prodAdded = "sys:cont:comp::prod_added";
  const prodChanged = "sys:cont:comp::prod_changed";
  const topRemoved = "sys:cont:comp::top_removed";
  const testChanged = "sys:cont:comp::test_changed";
  const layer = {
    layer: "symbol",
    nodes: [
      node(prodAdded, "added", 0, 10),
      node(prodChanged, "changed", 0, 20),
      node(topRemoved, "removed", 80, 0),
      node(testChanged, "changed", 0, 10, { is_test: true })
    ],
    edges_added: [],
    edges_removed: []
  };
  const state = baseState({
    hideTests: true,
    materialOnly: true,
    materialityPct: 5,
    topN: 1,
    nodeKinds: { added: true, changed: true, removed: true }
  });
  const partition = C4.partitionLayer(layer, state, ctx);
  const ledger = C4.hiddenLedger(layer, state, ctx, { partition });
  const byReason = new Map(ledger.entries.map((e) => [e.reason, e]));
  assert.equal(byReason.get("hidden-tests").nodeCount, 1);
  assert.equal(byReason.get("hidden-tests").largestNodeSharePct.toFixed(2), "1.00");
  assert.equal(byReason.get("materiality").nodeCount, 2);
  assert.equal(byReason.get("materiality").largestSharePct.toFixed(2), "2.00");
  assert.equal(ledger.accounting.rawNodeCount, 4);
  assert.equal(ledger.accounting.visibleNodeCount, 1);
  assert.equal(ledger.accounting.hiddenNodeCount, 3);
  assert.equal(ledger.accounting.reconcileNodes, true);
  assert.equal(ledger.accounting.reconcileEdges, true);
  assert.ok(C4.ledgerEntryText(byReason.get("materiality")).includes("Show all deltas"));
});

test("hiddenLedger reports change-kind entries separately and low-support outside the layer total", () => {
  const a = "sys:cont:comp::added";
  const b = "sys:cont:comp::removed";
  const layer = {
    layer: "symbol",
    nodes: [node(a, "added", 20, 20), node(b, "removed", 20, 20)],
    edges_added: [edge(a, b, true, 0, 20)],
    edges_removed: [edge(b, a, false, 20, 0)]
  };
  const state = baseState({
    materialOnly: false,
    nodeKinds: { added: true, changed: true, removed: false },
    edgeKinds: { added: false, removed: true }
  });
  const summary = { ignored: { symbol_nodes_added: 2, symbol_edges_removed: 1 } };
  const ledger = C4.hiddenLedger(layer, state, ctx, { summary, defaults: { materiality_pct: 1 } });
  const kinds = ledger.entries.filter((e) => e.reason === "change-kind");
  assert.equal(kinds.length, 2);
  assert.ok(kinds.some((e) => e.reasonLabel === "removed nodes" && e.nodeCount === 1));
  assert.ok(kinds.some((e) => e.reasonLabel === "added edges" && e.edgeCount === 1));
  const low = ledger.entries.find((e) => e.reason === "low-support");
  assert.equal(low.informational, true);
  assert.equal(low.nodeCount, 2);
  assert.equal(low.edgeCount, 1);
  assert.equal(low.reveal.action, "rebuild-low-support");
  assert.ok(C4.ledgerEntryText(low).includes("Min share filter cannot restore"));
  assert.equal(ledger.accounting.reconcileNodes, true);
  assert.equal(ledger.accounting.reconcileEdges, true);
  assert.equal(ledger.accounting.hiddenNodeCount, 1, "low-support is not part of the layer total");
  assert.equal(ledger.accounting.hiddenEdgeCount, 1, "low-support is not part of the layer total");
});

test("hiddenLedger keeps hidden-test node accounting aligned with the node-only note", () => {
  const fixtureCtx = { baseSamples: 53866, targetSamples: 53872 };
  const nodes = [];
  nodes.push(node("sys:cont:comp::tests::largest", "changed", 10243, 10137, {
    is_test: true,
    qualified_name: "tests::test_stuck_hub_is_force_killed_and_ports_reaped"
  }));
  for (let i = 0; i < 91; i++) {
    nodes.push(node("sys:cont:comp::test_" + i, "changed", 1, 1, { is_test: true }));
  }
  nodes.push(node("sys:cont:comp::prod", "changed", 50, 50));
  const layer = {
    layer: "symbol",
    nodes: nodes,
    edges_added: [edge("sys:cont:comp::prod", "sys:cont:comp::tests::largest", true, 0, 60)],
    edges_removed: []
  };
  const state = baseState({
    hideTests: true,
    focus: "sys:other",
    materialOnly: false,
    nodeKinds: { added: true, changed: false, removed: true }
  });
  const ledger = C4.hiddenLedger(layer, state, fixtureCtx);
  const entry = ledger.entries.find((e) => e.reason === "hidden-tests");
  assert.equal(entry.nodeCount, 92);
  assert.equal(entry.largestNodeSharePct.toFixed(2), "19.02");
  assert.equal(entry.edgeCount, 1, "touching edges are reported separately");
  assert.equal(entry.largestMaxSharePct.toFixed(2), "19.02");
  assert.equal(ledger.accounting.reconcileNodes, true);
});

test("residual sub-line separates node and edge counts and promotions decrement the residual", () => {
  const a = "sys:cont:comp::a";
  const b = "sys:cont:comp::b";
  const edgeKey = a + "\u0000" + b;
  const layer = {
    layer: "symbol",
    nodes: [node(a, "changed", 1, 1), node(b, "added", 0, 1)],
    edges_added: [edge(a, b, true, 0, 1)],
    edges_removed: []
  };
  const hidden = C4.partitionLayer(layer, baseState({
    materialityPct: 50,
    nodeKinds: { added: true, changed: true, removed: true },
    edgeKinds: { added: true, removed: true }
  }), ctx);
  assert.equal(hidden.residualNodes.length, 1);
  const r = hidden.residualNodes[0];
  assert.equal(r.sublabel, "Σ 0.30% · nodes +1 −0 ~1 · edges +1 −0");
  assert.equal(r.suppressedEdges[0].change, "added");
  assert.equal(r.suppressedEdges[0].from_label, "sys:cont:comp::a");
  assert.equal(r.suppressedNodes[0].change, "changed");

  const onePromoted = C4.partitionLayer(layer, baseState({
    materialityPct: 50,
    promotedNodes: [a],
    promotedEdges: []
  }), ctx);
  assert.equal(onePromoted.residualNodes.length, 1);
  assert.equal(onePromoted.residualNodes[0].suppressedNodeCount, 1);
  assert.equal(onePromoted.residualNodes[0].suppressedEdgeCount, 1);

  const allPromoted = C4.partitionLayer(layer, baseState({
    materialityPct: 50,
    promotedNodes: [a, b],
    promotedEdges: [edgeKey]
  }), ctx);
  assert.equal(allPromoted.residualNodes.length, 0);
});
