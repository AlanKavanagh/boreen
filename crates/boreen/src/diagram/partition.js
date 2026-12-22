"use strict";
const C4 = (globalThis.C4View = globalThis.C4View || {});

function toSet(value) {
  if (!value) return new Set();
  return value instanceof Set ? value : new Set(value);
}

C4.defaultFilterState = function (defaults, layer) {
  const d = defaults || {};
  const pct = Number(d.materiality_pct === undefined ? 1 : d.materiality_pct);
  return {
    hideTests: d.hide_tests === undefined ? true : !!d.hide_tests,
    materialOnly: pct > 0,
    materialityPct: pct,
    coverageOnly: false,
    minEdgeWeight: 0,
    topN: layer === "symbol" ? 40 : 0
  };
};

C4.filteredSymbolNodes = function (layerModel, state) {
  const nodes = (layerModel && layerModel.nodes) || [];
  const hideTests = !!(state && state.hideTests);
  const coverageOnly = !!(state && state.coverageOnly);
  return nodes.filter(function (n) {
    if (hideTests && n.is_test) return false;
    if (coverageOnly && !C4.passesCoverageFilter(C4.nodeCoverageStatus(n), coverageOnly)) return false;
    return true;
  });
};

C4.filteredSymbolEdges = function (layerModel, state) {
  const nodeMap = new Map(((layerModel && layerModel.nodes) || []).map(function (n) { return [n.id, n]; }));
  const hideTests = !!(state && state.hideTests);
  const coverageOnly = !!(state && state.coverageOnly);
  const pass = function (e, added) {
    if (hideTests) {
      const a = nodeMap.get(e.from), b = nodeMap.get(e.to);
      if ((a && a.is_test) || (b && b.is_test)) return false;
    }
    if (coverageOnly && !C4.passesCoverageFilter(C4.edgeCoverageStatus(e), coverageOnly)) return false;
    return true;
  };
  const out = [];
  for (const e of ((layerModel && layerModel.edges_added) || [])) {
    if (pass(e, true)) out.push(Object.assign({}, e, { added: true }));
  }
  for (const e of ((layerModel && layerModel.edges_removed) || [])) {
    if (pass(e, false)) out.push(Object.assign({}, e, { added: false }));
  }
  return out;
};

C4.hiddenTestSummary = function (layerModel, state, ctx) {
  const nodes = (layerModel && layerModel.nodes) || [];
  const coverageOnly = !!(state && state.coverageOnly);
  let count = 0;
  let largestMaxSharePct = 0;
  let largestLabel = "";
  for (const n of nodes) {
    if (!n.is_test) continue;
    if (coverageOnly && !C4.passesCoverageFilter(C4.nodeCoverageStatus(n), coverageOnly)) continue;
    count++;
    const share = C4.maxSharePct(ctx || {}, n.weight_base, n.weight_target);
    if (share > largestMaxSharePct) {
      largestMaxSharePct = share;
      largestLabel = n.qualified_name || n.label || n.id;
    }
  }
  return {
    count: count,
    largestMaxSharePct: largestMaxSharePct,
    largestLabel: largestLabel
  };
};

C4.partitionLayer = function (layerModel, state, ctx) {
  const layer = state.layer || layerModel.layer;
  const focus = state.focus || "";
  const hideTests = !!state.hideTests;
  const coverageOnly = !!state.coverageOnly;
  const materialityOn = !!state.materialOnly && Number(state.materialityPct) > 0;
  const threshold = Number(state.materialityPct) || 0;
  const promotedNodes = toSet(state.promotedNodes);
  const promotedEdges = toSet(state.promotedEdges);
  const selected = state.selected || null;
  const selectedEdge = state.selectedEdge || null;

  const rawNodes = layerModel.nodes || [];
  const rawNodeMap = new Map(rawNodes.map(function (n) { return [n.id, n]; }));
  const rawEdges = (layerModel.edges_added || []).map(function (e) { return Object.assign({}, e, { added: true }); })
    .concat((layerModel.edges_removed || []).map(function (e) { return Object.assign({}, e, { added: false }); }));

  const nodesPass = function (n) {
    if (!C4.matchesFocus(n.id, focus)) return false;
    if (hideTests && n.is_test) return false;
    if (coverageOnly && !C4.passesCoverageFilter(C4.nodeCoverageStatus(n), coverageOnly)) return false;
    return true;
  };
  const edgePass = function (e) {
    if (focus && !(C4.matchesFocus(e.from, focus) && C4.matchesFocus(e.to, focus))) return false;
    if (hideTests) {
      const a = rawNodeMap.get(e.from), b = rawNodeMap.get(e.to);
      if ((a && a.is_test) || (b && b.is_test)) return false;
    }
    if (coverageOnly && !C4.passesCoverageFilter(C4.edgeCoverageStatus(e), coverageOnly)) return false;
    return true;
  };

  const baseNodes = rawNodes.filter(nodesPass);
  const baseEdges = rawEdges.filter(edgePass);
  const baseNodeMap = new Map(baseNodes.map(function (n) { return [n.id, n]; }));

  const isPromotedEdge = function (e) { return promotedEdges.has(C4.edgeKey(e)); };
  const isPromotedNode = function (id) { return promotedNodes.has(id); };

  const materialEdges = materialityOn
    ? baseEdges.filter(function (e) { return isPromotedEdge(e) || C4.edgeSharePct(ctx, e) >= threshold; })
    : baseEdges.slice();
  const materialEndpointIds = new Set();
  for (const e of materialEdges) {
    materialEndpointIds.add(e.from);
    materialEndpointIds.add(e.to);
  }
  const materialNodes = materialityOn
    ? baseNodes.filter(function (n) {
        return isPromotedNode(n.id) || C4.maxSharePct(ctx, n.weight_base, n.weight_target) >= threshold || materialEndpointIds.has(n.id);
      })
    : baseNodes.slice();
  const materialNodeIds = new Set(materialNodes.map(function (n) { return n.id; }));
  const materialEdgeKeys = new Set(materialEdges.map(C4.edgeKey));

  const suppressedNodes = materialityOn ? baseNodes.filter(function (n) { return !materialNodeIds.has(n.id); }) : [];
  const suppressedEdges = materialityOn ? baseEdges.filter(function (e) { return !materialEdgeKeys.has(C4.edgeKey(e)); }) : [];

  const groups = new Map();
  function ensureGroup(groupId) {
    let g = groups.get(groupId);
    if (!g) {
      g = {
        groupId: groupId,
        suppressedNodes: [],
        suppressedEdges: [],
        nodeSharePct: 0,
        edgeSharePct: 0,
        added: 0,
        removed: 0,
        changed: 0,
        edgesAdded: 0,
        edgesRemoved: 0,
        weight_base: 0,
        weight_target: 0
      };
      groups.set(groupId, g);
    }
    return g;
  }

  for (const n of suppressedNodes) {
    const g = ensureGroup(C4.groupOf(layer, n.id));
    g.suppressedNodes.push({
      id: n.id,
      label: n.label || n.qualified_name || n.id,
      change: n.change,
      weight_base: n.weight_base,
      weight_target: n.weight_target,
      sharePct: C4.maxSharePct(ctx, n.weight_base, n.weight_target),
      file: n.file || null,
      line: n.line || null
    });
    g.nodeSharePct += C4.maxSharePct(ctx, n.weight_base, n.weight_target);
    g.weight_base += Number(n.weight_base) || 0;
    g.weight_target += Number(n.weight_target) || 0;
    if (n.change === "added") g.added++;
    else if (n.change === "removed") g.removed++;
    else g.changed++;
  }
  for (const e of suppressedEdges) {
    const g = ensureGroup(C4.groupOf(layer, e.from));
    g.suppressedEdges.push({
      from: e.from,
      to: e.to,
      added: !!e.added,
      change: e.change,
      weight_base: e.weight_base,
      weight_target: e.weight_target,
      sharePct: C4.edgeSharePct(ctx, e),
      coverage: e.coverage || null
    });
    g.edgeSharePct += C4.edgeSharePct(ctx, e);
    if (e.added) g.edgesAdded++;
    else g.edgesRemoved++;
  }

  const residualNodes = [];
  for (const g of groups.values()) {
    const total = g.suppressedNodes.length + g.suppressedEdges.length;
    if (!total) continue;
    const parsed = C4.parseGroup(layer, g.groupId);
    const summed = g.nodeSharePct + g.edgeSharePct;
    residualNodes.push({
      kind: "residual",
      id: "\u0000residual:" + g.groupId,
      groupId: g.groupId,
      system: parsed.system,
      container: parsed.container,
      component: parsed.component,
      change: "context",
      label: total + " minor delta" + (total === 1 ? "" : "s"),
      sublabel: "Σ " + summed.toFixed(2) + "% · +" + g.added + " −" + g.removed + " ~" + g.changed,
      weight_base: g.weight_base,
      weight_target: g.weight_target,
      nodeSharePct: g.nodeSharePct,
      edgeSharePct: g.edgeSharePct,
      summedSharePct: summed,
      suppressedNodeCount: g.suppressedNodes.length,
      suppressedEdgeCount: g.suppressedEdges.length,
      added: g.added,
      removed: g.removed,
      changed: g.changed,
      edgesAdded: g.edgesAdded,
      edgesRemoved: g.edgesRemoved,
      suppressedNodes: g.suppressedNodes,
      suppressedEdges: g.suppressedEdges,
      descendants: [],
      is_test: false
    });
  }
  residualNodes.sort(function (a, b) {
    if (b.summedSharePct !== a.summedSharePct) return b.summedSharePct - a.summedSharePct;
    return a.groupId < b.groupId ? -1 : a.groupId > b.groupId ? 1 : 0;
  });

  const selectedEdgeKey = selectedEdge || null;
  const afterMinWeightEdges = materialEdges.filter(function (e) {
    if (isPromotedEdge(e)) return true;
    if (selectedEdgeKey && C4.edgeKey(e) === selectedEdgeKey) return true;
    if (!(Number(state.minEdgeWeight) > 0)) return true;
    const w = e.added ? Number(e.weight_target) || 0 : Number(e.weight_base) || 0;
    return w >= Number(state.minEdgeWeight);
  });

  const incidentWeight = new Map();
  for (const e of afterMinWeightEdges) {
    const w = Math.max(Number(e.weight_base) || 0, Number(e.weight_target) || 0);
    incidentWeight.set(e.from, (incidentWeight.get(e.from) || 0) + w);
    incidentWeight.set(e.to, (incidentWeight.get(e.to) || 0) + w);
  }
  const importance = function (n) {
    const sm = Math.abs(C4.shareDeltaPct(ctx, n.weight_base, n.weight_target));
    const wm = Math.abs((Number(n.weight_target) || 0) - (Number(n.weight_base) || 0));
    return sm * 1000000 + wm + 0.15 * (incidentWeight.get(n.id) || 0);
  };

  const topN = Number(state.topN) || 0;
  let keptNodeIds = new Set(materialNodes.map(function (n) { return n.id; }));
  let topFiltered = false;
  if (topN > 0 && materialNodes.length > topN) {
    const ranked = materialNodes.slice().sort(function (a, b) {
      const sa = importance(a), sb = importance(b);
      if (sb !== sa) return sb - sa;
      return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
    });
    keptNodeIds = new Set(ranked.slice(0, topN).map(function (n) { return n.id; }));
    if (selected) keptNodeIds.add(selected);
    for (const id of promotedNodes) {
      if (baseNodeMap.has(id)) keptNodeIds.add(id);
    }
    topFiltered = true;
  } else if (selected && baseNodeMap.has(selected) && materialNodeIds.has(selected)) {
    keptNodeIds.add(selected);
  }

  const keptEdges = afterMinWeightEdges.filter(function (e) {
    if (isPromotedEdge(e)) return true;
    if (selectedEdgeKey && C4.edgeKey(e) === selectedEdgeKey) return true;
    if (!topFiltered) return true;
    if (keptNodeIds.has(e.from) || keptNodeIds.has(e.to)) return true;
    return false;
  });

  const visibleNodeMap = new Map();
  for (const n of materialNodes) {
    if (keptNodeIds.has(n.id)) visibleNodeMap.set(n.id, n);
  }
  const addContextNode = function (id) {
    if (visibleNodeMap.has(id)) return;
    const raw = rawNodeMap.get(id);
    if (raw) {
      visibleNodeMap.set(id, Object.assign({}, raw, { change: "context", is_context: true }));
      return;
    }
    const parsed = C4.parseParts(id);
    visibleNodeMap.set(id, {
      id: id,
      change: "context",
      system: parsed.system,
      container: parsed.container,
      component: parsed.component,
      label: id,
      qualified_name: null,
      file: null,
      line: null,
      kind: null,
      signature: null,
      weight_base: 0,
      weight_target: 0,
      is_test: false,
      is_context: true,
      descendants: []
    });
  };
  for (const e of keptEdges) {
    addContextNode(e.from);
    addContextNode(e.to);
  }
  for (const r of residualNodes) visibleNodeMap.set(r.id, r);

  const nodes = Array.from(visibleNodeMap.values()).sort(function (a, b) {
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
  });

  return {
    layer: layer,
    nodes: nodes,
    edges: keptEdges,
    materialNodes: nodes.filter(function (n) { return n.kind !== "residual"; }),
    materialEdges: keptEdges,
    residualNodes: residualNodes,
    suppressedNodes: suppressedNodes,
    suppressedEdges: suppressedEdges,
    topFiltered: topFiltered,
    counts: {
      rawNodes: rawNodes.length,
      rawEdges: rawEdges.length,
      materialNodeCount: nodes.filter(function (n) { return n.kind !== "residual"; }).length,
      materialEdgeCount: keptEdges.length,
      residualCount: residualNodes.length,
      foldedNodes: suppressedNodes.length,
      foldedEdges: suppressedEdges.length
    }
  };
};

C4.summarizeLayer = function (partition) {
  let added = 0, removed = 0, changed = 0;
  for (const n of partition.nodes) {
    if (n.kind === "residual" || n.is_context) continue;
    if (n.change === "added") added++;
    else if (n.change === "removed") removed++;
    else if (n.change === "changed") changed++;
  }
  let edgesAdded = 0, edgesRemoved = 0;
  for (const e of partition.materialEdges) {
    if (e.added) edgesAdded++;
    else edgesRemoved++;
  }
  let foldedNodes = 0, foldedEdges = 0;
  for (const r of partition.residualNodes) {
    foldedNodes += r.suppressedNodeCount;
    foldedEdges += r.suppressedEdgeCount;
  }
  return {
    added: added,
    removed: removed,
    changed: changed,
    edgesAdded: edgesAdded,
    edgesRemoved: edgesRemoved,
    foldedNodes: foldedNodes,
    foldedEdges: foldedEdges,
    residualCount: partition.residualNodes.length
  };
};

C4.selectLabelledEdges = function (edges, selectedEdgeKey, ctx, limit) {
  const max = limit === undefined ? 10 : limit;
  const sorted = edges.slice().sort(function (a, b) {
    const sa = C4.edgeSharePct(ctx, a), sb = C4.edgeSharePct(ctx, b);
    if (sb !== sa) return sb - sa;
    if (a.from !== b.from) return a.from < b.from ? -1 : 1;
    if (a.to !== b.to) return a.to < b.to ? -1 : 1;
    return 0;
  });
  const labelled = new Set(sorted.slice(0, max).map(C4.edgeKey));
  if (selectedEdgeKey) {
    for (const e of edges) {
      if (C4.edgeKey(e) === selectedEdgeKey) {
        labelled.add(selectedEdgeKey);
        break;
      }
    }
  }
  return labelled;
};

if (typeof module !== "undefined" && module.exports) module.exports = C4;
