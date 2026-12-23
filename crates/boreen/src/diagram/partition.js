"use strict";
const C4 = (globalThis.C4View = globalThis.C4View || {});

function toSet(value) {
  if (!value) return new Set();
  return value instanceof Set ? value : new Set(value);
}

function freshNodeKinds() {
  return { added: true, changed: true, removed: true };
}

function freshEdgeKinds() {
  return { added: true, removed: true };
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
    topN: layer === "symbol" ? 40 : 0,
    nodeKinds: freshNodeKinds(),
    edgeKinds: freshEdgeKinds()
  };
};

C4.nodeKindEnabled = function (node, state) {
  if (!node) return true;
  const kinds = state && state.nodeKinds;
  if (!kinds) return true;
  const kind = node.change;
  if (!kind || kind === "context") return true;
  return kinds[kind] !== false;
};

function edgeKindOf(edge) {
  if (!edge) return "added";
  if (edge.added === false) return "removed";
  if (edge.change === "removed") return "removed";
  if (edge.change === "added") return "added";
  if (edge.change === "changed") return "changed";
  return "added";
}

C4.edgeKindEnabled = function (edge, state) {
  if (!edge) return true;
  const kinds = state && state.edgeKinds;
  if (!kinds) return true;
  return kinds[edgeKindOf(edge)] !== false;
};

C4.filteredSymbolNodes = function (layerModel, state) {
  const nodes = (layerModel && layerModel.nodes) || [];
  const hideTests = !!(state && state.hideTests);
  const coverageOnly = !!(state && state.coverageOnly);
  return nodes.filter(function (n) {
    if (hideTests && n.is_test) return false;
    if (coverageOnly && !C4.passesCoverageFilter(C4.nodeCoverageStatus(n), coverageOnly)) return false;
    if (!C4.nodeKindEnabled(n, state)) return false;
    return true;
  });
};

C4.filteredSymbolEdges = function (layerModel, state) {
  const nodeMap = new Map(((layerModel && layerModel.nodes) || []).map(function (n) { return [n.id, n]; }));
  const hideTests = !!(state && state.hideTests);
  const coverageOnly = !!(state && state.coverageOnly);
  const pass = function (e) {
    if (hideTests) {
      const a = nodeMap.get(e.from), b = nodeMap.get(e.to);
      if ((a && a.is_test) || (b && b.is_test)) return false;
    }
    if (coverageOnly && !C4.passesCoverageFilter(C4.edgeCoverageStatus(e), coverageOnly)) return false;
    if (!C4.edgeKindEnabled(e, state)) return false;
    return true;
  };
  const out = [];
  for (const e of ((layerModel && layerModel.edges_added) || [])) {
    if (pass(Object.assign({}, e, { added: true }))) out.push(Object.assign({}, e, { added: true, change: "added" }));
  }
  for (const e of ((layerModel && layerModel.edges_removed) || [])) {
    if (pass(Object.assign({}, e, { added: false }))) out.push(Object.assign({}, e, { added: false, change: "removed" }));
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

function rawEdges(layerModel) {
  return (layerModel && layerModel.edges_added || []).map(function (e) {
    return Object.assign({}, e, { added: true, change: "added" });
  }).concat((layerModel && layerModel.edges_removed || []).map(function (e) {
    return Object.assign({}, e, { added: false, change: "removed" });
  }));
}

function nodeShare(ctx, node) {
  return C4.maxSharePct(ctx || {}, node && node.weight_base, node && node.weight_target);
}

function edgeShare(ctx, edge) {
  return C4.edgeSharePct(ctx || {}, edge);
}

function maxNodeShare(ctx, nodes) {
  let max = 0;
  for (const node of nodes) max = Math.max(max, nodeShare(ctx, node));
  return max;
}

function maxEdgeShare(ctx, edges) {
  let max = 0;
  for (const edge of edges) max = Math.max(max, edgeShare(ctx, edge));
  return max;
}

function sourceOf(node) {
  if (!node || !node.file) return "";
  return node.file + (node.line ? ":" + node.line : "");
}

function makeStage(reason, nodes, edges) {
  return { reason: reason, nodes: nodes || [], edges: edges || [] };
}

C4.partitionLayer = function (layerModel, state, ctx) {
  const layer = state.layer || layerModel.layer;
  const rawNodes = layerModel.nodes || [];
  const rawNodeMap = new Map(rawNodes.map(function (n) { return [n.id, n]; }));
  const rawEdgeList = rawEdges(layerModel);
  const hideTests = !!state.hideTests;
  const coverageOnly = !!state.coverageOnly;
  const materialityOn = !!state.materialOnly && Number(state.materialityPct) > 0;
  const threshold = Number(state.materialityPct) || 0;
  const focus = state.focus || "";
  const fileFilter = Array.isArray(state.fileFilter) ? state.fileFilter.filter(Boolean) : [];
  const fileSet = fileFilter.length ? new Set(fileFilter) : null;
  const minEdgeWeight = Number(state.minEdgeWeight) || 0;
  const topN = Number(state.topN) || 0;
  const promotedNodes = toSet(state.promotedNodes);
  const promotedEdges = toSet(state.promotedEdges);
  const selected = state.selected || null;
  const selectedEdge = state.selectedEdge || null;

  let nodes = rawNodes.slice();
  let edges = rawEdgeList.slice();
  const hiddenStages = [];

  function stage(reason, keepNode, keepEdge) {
    const removedNodes = [];
    const keptNodes = [];
    for (const n of nodes) {
      if (!keepNode || keepNode(n)) keptNodes.push(n);
      else removedNodes.push(n);
    }
    const removedEdges = [];
    const keptEdges = [];
    for (const e of edges) {
      if (!keepEdge || keepEdge(e)) keptEdges.push(e);
      else removedEdges.push(e);
    }
    nodes = keptNodes;
    edges = keptEdges;
    hiddenStages.push(makeStage(reason, removedNodes, removedEdges));
  }

  stage("coverage",
    coverageOnly ? function (n) { return C4.passesCoverageFilter(C4.nodeCoverageStatus(n), true); } : null,
    coverageOnly ? function (e) { return C4.passesCoverageFilter(C4.edgeCoverageStatus(e), true); } : null);

  stage("hidden-tests",
    hideTests ? function (n) { return !n.is_test; } : null,
    hideTests ? function (e) {
      const a = rawNodeMap.get(e.from), b = rawNodeMap.get(e.to);
      return !((a && a.is_test) || (b && b.is_test));
    } : null);

  stage("change-kinds",
    function (n) { return C4.nodeKindEnabled(n, state); },
    function (e) { return C4.edgeKindEnabled(e, state); });

  stage("focus",
    function (n) { return C4.matchesFocus(n.id, focus); },
    function (e) { return !focus || (C4.matchesFocus(e.from, focus) && C4.matchesFocus(e.to, focus)); });

  stage("file-filter",
    fileSet ? function (n) { return fileSet.has(C4.nodeFileKey(n)); } : null,
    fileSet ? function (e) {
      const a = rawNodeMap.get(e.from), b = rawNodeMap.get(e.to);
      return !!(a && b && fileSet.has(C4.nodeFileKey(a)) && fileSet.has(C4.nodeFileKey(b)));
    } : null);

  if (materialityOn) {
    const materialEdges = edges.filter(function (e) {
      return promotedEdges.has(C4.edgeKey(e)) || edgeShare(ctx, e) >= threshold;
    });
    const materialEdgeKeys = new Set(materialEdges.map(C4.edgeKey));
    const materialEndpointIds = new Set();
    for (const e of materialEdges) {
      materialEndpointIds.add(e.from);
      materialEndpointIds.add(e.to);
    }
    const currentNodes = nodes;
    const materialNodes = currentNodes.filter(function (n) {
      return promotedNodes.has(n.id) || nodeShare(ctx, n) >= threshold || materialEndpointIds.has(n.id);
    });
    const materialNodeIds = new Set(materialNodes.map(function (n) { return n.id; }));
    const materialEdgeKeySet = materialEdgeKeys;
    stage("materiality",
      function (n) { return materialNodeIds.has(n.id); },
      function (e) { return materialEdgeKeySet.has(C4.edgeKey(e)); });
  } else {
    stage("materiality", null, null);
  }

  stage("min-edge-weight",
    null,
    minEdgeWeight > 0 ? function (e) {
      const key = C4.edgeKey(e);
      if (promotedEdges.has(key)) return true;
      if (selectedEdge && key === selectedEdge) return true;
      const w = e.added ? Number(e.weight_target) || 0 : Number(e.weight_base) || 0;
      return w >= minEdgeWeight;
    } : null);

  let topFiltered = false;
  if (topN > 0 && nodes.length > topN) {
    topFiltered = true;
    const incidentWeight = new Map();
    for (const e of edges) {
      const w = Math.max(Number(e.weight_base) || 0, Number(e.weight_target) || 0);
      incidentWeight.set(e.from, (incidentWeight.get(e.from) || 0) + w);
      incidentWeight.set(e.to, (incidentWeight.get(e.to) || 0) + w);
    }
    const importance = function (n) {
      const sm = Math.abs(C4.shareDeltaPct(ctx, n.weight_base, n.weight_target));
      const wm = Math.abs((Number(n.weight_target) || 0) - (Number(n.weight_base) || 0));
      return sm * 1000000 + wm + 0.15 * (incidentWeight.get(n.id) || 0);
    };
    const ranked = nodes.slice().sort(function (a, b) {
      const sa = importance(a), sb = importance(b);
      if (sb !== sa) return sb - sa;
      return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
    });
    const nodeIds = new Set(nodes.map(function (n) { return n.id; }));
    const keptNodeIds = new Set(ranked.slice(0, topN).map(function (n) { return n.id; }));
    if (selected && nodeIds.has(selected)) keptNodeIds.add(selected);
    for (const id of promotedNodes) {
      if (nodeIds.has(id)) keptNodeIds.add(id);
    }
    stage("top-n",
      function (n) { return keptNodeIds.has(n.id); },
      function (e) {
        const key = C4.edgeKey(e);
        if (promotedEdges.has(key)) return true;
        if (selectedEdge && key === selectedEdge) return true;
        const fromMaterial = nodeIds.has(e.from);
        const toMaterial = nodeIds.has(e.to);
        if (fromMaterial && toMaterial && !keptNodeIds.has(e.from) && !keptNodeIds.has(e.to)) return false;
        return true;
      });
  } else {
    stage("top-n", null, null);
  }

  const materialityStage = hiddenStages.find(function (s) { return s.reason === "materiality"; });
  const suppressedNodes = materialityStage ? materialityStage.nodes : [];
  const suppressedEdges = materialityStage ? materialityStage.edges : [];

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
      qualified_name: n.qualified_name || null,
      change: n.change,
      weight_base: n.weight_base,
      weight_target: n.weight_target,
      sharePct: nodeShare(ctx, n),
      file: n.file || null,
      line: n.line || null
    });
    g.nodeSharePct += nodeShare(ctx, n);
    g.weight_base += Number(n.weight_base) || 0;
    g.weight_target += Number(n.weight_target) || 0;
    if (n.change === "added") g.added++;
    else if (n.change === "removed") g.removed++;
    else g.changed++;
  }
  for (const e of suppressedEdges) {
    const g = ensureGroup(C4.groupOf(layer, e.from));
    const fromRaw = rawNodeMap.get(e.from);
    const toRaw = rawNodeMap.get(e.to);
    g.suppressedEdges.push({
      from: e.from,
      to: e.to,
      added: !!e.added,
      change: e.change || (e.added ? "added" : "removed"),
      from_label: fromRaw ? (fromRaw.label || fromRaw.qualified_name || fromRaw.id) : e.from,
      to_label: toRaw ? (toRaw.label || toRaw.qualified_name || toRaw.id) : e.to,
      fromSource: sourceOf(fromRaw),
      toSource: sourceOf(toRaw),
      weight_base: e.weight_base,
      weight_target: e.weight_target,
      sharePct: edgeShare(ctx, e),
      coverage: e.coverage || null
    });
    g.edgeSharePct += edgeShare(ctx, e);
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
      sublabel: "Σ " + summed.toFixed(2) + "% · nodes +" + g.added + " −" + g.removed + " ~" + g.changed +
        " · edges +" + g.edgesAdded + " −" + g.edgesRemoved,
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

  const visibleNodeMap = new Map();
  for (const n of nodes) visibleNodeMap.set(n.id, n);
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
  for (const e of edges) {
    addContextNode(e.from);
    addContextNode(e.to);
  }
  for (const r of residualNodes) visibleNodeMap.set(r.id, r);

  const visibleNodes = Array.from(visibleNodeMap.values()).sort(function (a, b) {
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
  });
  const deltaNodes = visibleNodes.filter(function (n) { return n.kind !== "residual" && !n.is_context; });
  const contextNodes = visibleNodes.filter(function (n) { return n.is_context && n.kind !== "residual"; });

  return {
    layer: layer,
    nodes: visibleNodes,
    edges: edges,
    materialNodes: deltaNodes,
    materialEdges: edges,
    residualNodes: residualNodes,
    suppressedNodes: suppressedNodes,
    suppressedEdges: suppressedEdges,
    topFiltered: topFiltered,
    hiddenStages: hiddenStages,
    counts: {
      rawNodes: rawNodes.length,
      rawEdges: rawEdgeList.length,
      materialNodeCount: deltaNodes.length,
      contextNodeCount: contextNodes.length,
      materialEdgeCount: edges.length,
      residualCount: residualNodes.length,
      foldedNodes: suppressedNodes.length,
      foldedEdges: suppressedEdges.length
    }
  };
};

function lowSupportEntry(summary, defaults) {
  const ignored = summary && summary.ignored;
  if (!ignored) return null;
  let nodeCount = 0;
  let edgeCount = 0;
  for (const key of ["symbol_nodes_added", "symbol_nodes_removed", "symbol_nodes_changed"]) {
    nodeCount += Number(ignored[key]) || 0;
  }
  for (const key of ["symbol_edges_added", "symbol_edges_removed"]) {
    edgeCount += Number(ignored[key]) || 0;
  }
  if (!nodeCount && !edgeCount) return null;
  const raw = Number(defaults && defaults.materiality_pct);
  const threshold = Number.isFinite(raw) ? raw : 0;
  const summaryText = (nodeCount + edgeCount) + " low-support symbol delta" +
    ((nodeCount + edgeCount) === 1 ? "" : "s") + " ignored below " + threshold + "% support";
  const reveal = {
    action: "rebuild-low-support",
    label: "Rebuild boreen diff with --min-share below " + threshold + "%",
    description: "the report Min share filter cannot restore them"
  };
  return {
    reason: "low-support",
    reasonLabel: "Low-support gating",
    nodeCount: nodeCount,
    edgeCount: edgeCount,
    count: nodeCount + edgeCount,
    largestNodeSharePct: null,
    largestEdgeSharePct: null,
    largestSharePct: null,
    informational: true,
    summaryText: summaryText,
    reveal: reveal
  };
}

function makeEntry(reason, reasonLabel, nodes, edges, ctx, reveal) {
  const nodeCount = nodes.length;
  const edgeCount = edges.length;
  if (!nodeCount && !edgeCount) return null;
  const largestNode = nodeCount ? maxNodeShare(ctx, nodes) : 0;
  const largestEdge = edgeCount ? maxEdgeShare(ctx, edges) : 0;
  return {
    reason: reason,
    reasonLabel: reasonLabel,
    nodeCount: nodeCount,
    edgeCount: edgeCount,
    count: nodeCount + edgeCount,
    largestNodeSharePct: nodeCount ? largestNode : null,
    largestEdgeSharePct: edgeCount ? largestEdge : null,
    largestSharePct: Math.max(largestNode, largestEdge),
    informational: false,
    reveal: reveal || null
  };
}

C4.ledgerEntryText = function (entry, options) {
  const opts = options || {};
  if (!entry) return "";
  if (entry.reason === "low-support") {
    return (entry.summaryText || "") + " · " +
      (entry.reveal && entry.reveal.label ? entry.reveal.label : "rebuild with lower --min-share") +
      (entry.reveal && entry.reveal.description ? " (" + entry.reveal.description + ")" : "");
  }
  const parts = [];
  if (entry.nodeCount > 0) {
    const noun = entry.reason === "hidden-tests" ? "hidden test symbol delta" : "hidden node delta";
    parts.push(entry.nodeCount + " " + noun + (entry.nodeCount === 1 ? "" : "s"));
  }
  if (entry.edgeCount > 0) {
    const noun = entry.reason === "hidden-tests" ? "touching edge delta" : "hidden edge delta";
    parts.push(entry.edgeCount + " " + noun + (entry.edgeCount === 1 ? "" : "s"));
  }
  let text = (entry.reasonLabel ? entry.reasonLabel + ": " : "") + parts.join(" and ");
  const largest = entry.reason === "hidden-tests" ? entry.largestNodeSharePct : entry.largestSharePct;
  if (Number(largest) > 0) text += " (largest " + Number(largest).toFixed(2) + "% max-side share)";
  if (!opts.omitReveal && entry.reveal && entry.reveal.label) {
    text += " · " + entry.reveal.label +
      (entry.reveal.description ? " (" + entry.reveal.description + ")" : "");
  }
  return text;
};

C4.hiddenLedger = function (layerModel, state, ctx, options) {
  const opts = options || {};
  const layer = (layerModel && layerModel.layer) || (state && state.layer) || "";
  const partition = opts.partition || C4.partitionLayer(layerModel, state, ctx);
  const summary = opts.summary || null;
  const defaults = opts.defaults || {};
  const stageMap = new Map((partition.hiddenStages || []).map(function (s) { return [s.reason, s]; }));
  const entries = [];

  const low = lowSupportEntry(summary, defaults);
  if (low) entries.push(low);

  const coverage = stageMap.get("coverage");
  if (coverage) {
    const entry = makeEntry("coverage", "Coverage filter", coverage.nodes, coverage.edges, ctx, {
      action: "clear-coverage",
      label: "Clear Uncovered/partial only",
      description: null
    });
    if (entry) entries.push(entry);
  }

  const hiddenTests = stageMap.get("hidden-tests");
  if (hiddenTests && (hiddenTests.nodes.length || hiddenTests.edges.length)) {
    const summaryMany = C4.hiddenTestSummary(layerModel, state, ctx);
    if (summaryMany.count || hiddenTests.edges.length) {
      const reveal = {
        action: "toggle-hide-tests",
        label: "Show tests",
        description: "uncheck Hide tests/benches"
      };
      const edgeCount = hiddenTests.edges.length;
      const largestEdge = edgeCount ? maxEdgeShare(ctx, hiddenTests.edges) : 0;
      entries.push({
        reason: "hidden-tests",
        reasonLabel: "Hidden tests",
        nodeCount: summaryMany.count,
        edgeCount: edgeCount,
        count: summaryMany.count + edgeCount,
        largestNodeSharePct: summaryMany.count ? summaryMany.largestMaxSharePct : 0,
        largestEdgeSharePct: edgeCount ? largestEdge : null,
        largestSharePct: Math.max(summaryMany.count ? summaryMany.largestMaxSharePct : 0, largestEdge),
        largestMaxSharePct: summaryMany.largestMaxSharePct,
        largestLabel: summaryMany.largestLabel,
        informational: false,
        reveal: reveal
      });
    }
  }

  const changeKinds = stageMap.get("change-kinds");
  if (changeKinds) {
    const nodeGroups = new Map();
    for (const n of changeKinds.nodes) {
      const kind = n.change || "changed";
      if (!nodeGroups.has(kind)) nodeGroups.set(kind, []);
      nodeGroups.get(kind).push(n);
    }
    for (const [kind, list] of nodeGroups.entries()) {
      const entry = makeEntry("change-kind", kind + " nodes", list, [], ctx, {
        action: "enable-change-kind",
        group: "node",
        kind: kind,
        label: "Show " + kind + " nodes",
        description: null
      });
      if (entry) entries.push(entry);
    }
    const edgeGroups = new Map();
    for (const e of changeKinds.edges) {
      const kind = edgeKindOf(e);
      if (!edgeGroups.has(kind)) edgeGroups.set(kind, []);
      edgeGroups.get(kind).push(e);
    }
    for (const [kind, list] of edgeGroups.entries()) {
      const entry = makeEntry("change-kind", kind + " edges", [], list, ctx, {
        action: "enable-change-kind",
        group: "edge",
        kind: kind,
        label: "Show " + kind + " edges",
        description: null
      });
      if (entry) entries.push(entry);
    }
  }

  const focus = stageMap.get("focus");
  if (focus) {
    const entry = makeEntry("focus", "Focus filter", focus.nodes, focus.edges, ctx, {
      action: "clear-focus",
      label: "Clear focus",
      description: null
    });
    if (entry) entries.push(entry);
  }

  const fileFilter = stageMap.get("file-filter");
  if (fileFilter) {
    const entry = makeEntry("file-filter", "File filter", fileFilter.nodes, fileFilter.edges, ctx, {
      action: "clear-file-filter",
      label: "Clear file filter",
      description: null
    });
    if (entry) entries.push(entry);
  }

  const materiality = stageMap.get("materiality");
  if (materiality) {
    const entry = makeEntry("materiality", "Materiality threshold", materiality.nodes, materiality.edges, ctx, {
      action: "show-all-deltas",
      label: "Show all deltas",
      description: null
    });
    if (entry) entries.push(entry);
  }

  const minEdge = stageMap.get("min-edge-weight");
  if (minEdge) {
    const entry = makeEntry("min-edge-weight", "Minimum edge weight", minEdge.nodes, minEdge.edges, ctx, {
      action: "clear-min-edge",
      label: "Set Min edge weight to 0",
      description: null
    });
    if (entry) entries.push(entry);
  }

  const top = stageMap.get("top-n");
  if (top) {
    const entry = makeEntry("top-n", "Top-N cap", top.nodes, top.edges, ctx, {
      action: "raise-top-n",
      label: "Set Top nodes to All",
      description: null
    });
    if (entry) entries.push(entry);
  }

  const rawNodeCount = (layerModel && layerModel.nodes ? layerModel.nodes.length : 0);
  const rawEdgeCount = (layerModel && layerModel.edges_added ? layerModel.edges_added.length : 0) +
    (layerModel && layerModel.edges_removed ? layerModel.edges_removed.length : 0);
  const visibleNodeCount = (partition.nodes || []).filter(function (n) {
    return n.kind !== "residual" && !n.is_context;
  }).length;
  const visibleEdgeCount = (partition.edges || []).length;
  let hiddenNodeCount = 0;
  let hiddenEdgeCount = 0;
  for (const entry of entries) {
    if (entry.informational) continue;
    hiddenNodeCount += entry.nodeCount;
    hiddenEdgeCount += entry.edgeCount;
  }
  return {
    layer: layer,
    entries: entries,
    visible: { nodeCount: visibleNodeCount, edgeCount: visibleEdgeCount },
    accounting: {
      rawNodeCount: rawNodeCount,
      rawEdgeCount: rawEdgeCount,
      visibleNodeCount: visibleNodeCount,
      visibleEdgeCount: visibleEdgeCount,
      hiddenNodeCount: hiddenNodeCount,
      hiddenEdgeCount: hiddenEdgeCount,
      reconcileNodes: visibleNodeCount + hiddenNodeCount === rawNodeCount,
      reconcileEdges: visibleEdgeCount + hiddenEdgeCount === rawEdgeCount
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
