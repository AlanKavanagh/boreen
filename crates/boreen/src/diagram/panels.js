const V = globalThis.C4View;

function svgEl(tag, attrs) {
  const el = document.createElementNS(SVG_NS, tag);
  if (attrs) {
    for (const key of Object.keys(attrs)) el.setAttribute(key, String(attrs[key]));
  }
  return el;
}

function htmlEl(tag, text, className) {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined && text !== null) el.textContent = String(text);
  return el;
}

function clear(el) {
  while (el.firstChild) el.removeChild(el.firstChild);
}

function changeColor(change) {
  if (change === "added") return { fill: "#d1fae5", stroke: "#059669" };
  if (change === "removed") return { fill: "#fee2e2", stroke: "#dc2626" };
  if (change === "changed") return { fill: "#fef3c7", stroke: "#d97706" };
  return { fill: "#f1f5f9", stroke: "#64748b" };
}

function changeGlyph(change) {
  if (change === "added") return "+";
  if (change === "removed") return "−";
  if (change === "changed") return "~";
  if (change === "context") return "·";
  return "";
}

function badge(change) {
  const glyph = changeGlyph(change);
  return htmlEl("span", glyph ? glyph + " " + change : change, "badge " + String(change || "context"));
}

function showAllDeltas() {
  state.materialOnly = false;
  syncControls();
  render();
}

function lowerThresholdTo(pct) {
  state.materialOnly = true;
  state.materialityPct = pct;
  syncControls();
  render();
}

function clearSelection() {
  state.selected = null;
  state.selectedEdge = null;
  state.zoomTo = null;
}

function resetFilters() {
  const filterState = V.defaultFilterState(defaults, state.layer);
  Object.assign(state, filterState);
  state.focus = "";
  state.fileFilter = [];
  clearPromotions();
  clearSelection();
  state.view = { x: 0, y: 0, k: 1 };
  state.lastLayoutKey = null;
  syncControls();
  render();
}

function hasCoverage() {
  return V.modelHasCoverage(model);
}

function coverageColors(status) {
  if (!state.coverageOnly) {
    return { fill: "#ffffff", stroke: "#cbd5e1", text: "#334155" };
  }
  if (status === "covered") return { fill: "#d1fae5", stroke: "#059669", text: "#065f46" };
  if (status === "partial") return { fill: "#fef3c7", stroke: "#d97706", text: "#92400e" };
  if (status === "uncovered") return { fill: "#fee2e2", stroke: "#dc2626", text: "#991b1b" };
  return { fill: "#f1f5f9", stroke: "#64748b", text: "#475569" };
}

function currentLayer() {
  return (model.layers && model.layers[state.layer]) || { nodes: [], edges_added: [], edges_removed: [] };
}

function symbolLayer() {
  return (model.layers && model.layers.symbol) || { layer: "symbol", nodes: [], edges_added: [], edges_removed: [] };
}

function modelCtx() {
  return {
    baseSamples: Number(summary.base_samples) || 0,
    targetSamples: Number(summary.target_samples) || 0
  };
}

function layerCtx() {
  return Object.assign({ layer: state.layer }, modelCtx());
}

function layerState(extra) {
  return Object.assign({
    layer: state.layer,
    focus: state.focus,
    fileFilter: state.fileFilter || [],
    hideTests: state.hideTests,
    coverageOnly: state.coverageOnly,
    materialOnly: state.materialOnly,
    materialityPct: state.materialityPct,
    topN: state.topN,
    minEdgeWeight: state.minEdgeWeight,
    nodeKinds: state.nodeKinds,
    edgeKinds: state.edgeKinds,
    promotedNodes: state.promotedNodes,
    promotedEdges: state.promotedEdges,
    selected: state.selected,
    selectedEdge: state.selectedEdge
  }, extra || {});
}

function currentPartition(extra) {
  return V.partitionLayer(currentLayer(), layerState(extra), modelCtx());
}

function symbolViewState() {
  return layerState({
    layer: "symbol",
    focus: "",
    fileFilter: [],
    topN: 0,
    minEdgeWeight: 0,
    selected: null,
    selectedEdge: null
  });
}

function symbolPartition() {
  return V.partitionLayer(symbolLayer(), symbolViewState(), modelCtx());
}

function ledgerFor(layerModel, viewState, partition) {
  return V.hiddenLedger(layerModel, viewState, modelCtx(), {
    partition: partition,
    summary: summary,
    defaults: defaults
  });
}

function currentLedger(partition) {
  return ledgerFor(currentLayer(), layerState(), partition || currentPartition());
}

function symbolLedger(partition) {
  return ledgerFor(symbolLayer(), symbolViewState(), partition || symbolPartition());
}

function hiddenTestCorpus() {
  return V.hiddenTestSummary(symbolLayer(), state, modelCtx());
}

function hiddenTestNote(summary) {
  if (!summary) return "";
  const count = summary.nodeCount !== undefined ? summary.nodeCount : summary.count;
  if (!count) return "";
  const largest = summary.largestNodeSharePct !== undefined
    ? summary.largestNodeSharePct
    : summary.largestMaxSharePct;
  let text = count + " hidden test symbol delta" + (count === 1 ? "" : "s");
  if (Number(largest) > 0) {
    text += " (largest " + Number(largest).toFixed(2) + "% max-side share)";
  }
  return text;
}

function showAllChangeKinds() {
  state.nodeKinds = { added: true, changed: true, removed: true };
  state.edgeKinds = { added: true, removed: true };
  syncControls();
  render();
}

function applyLedgerReveal(entry) {
  const reveal = entry && entry.reveal;
  if (!reveal || reveal.action === "rebuild-low-support") return;
  if (reveal.action === "toggle-hide-tests") {
    state.hideTests = false;
  } else if (reveal.action === "clear-coverage") {
    state.coverageOnly = false;
  } else if (reveal.action === "enable-change-kind") {
    if (reveal.group === "node") state.nodeKinds[reveal.kind] = true;
    else state.edgeKinds[reveal.kind] = true;
  } else if (reveal.action === "clear-focus") {
    state.focus = "";
    state.selected = null;
    state.selectedEdge = null;
    state.lastLayoutKey = null;
    clearPromotions();
  } else if (reveal.action === "clear-file-filter") {
    state.fileFilter = [];
    state.selected = null;
    state.selectedEdge = null;
    state.lastLayoutKey = null;
    clearPromotions();
  } else if (reveal.action === "show-all-deltas") {
    state.materialOnly = false;
  } else if (reveal.action === "clear-min-edge") {
    state.minEdgeWeight = 0;
  } else if (reveal.action === "raise-top-n") {
    state.topN = 0;
  }
  syncControls();
  render();
}

function ledgerRevealButton(entry, className) {
  if (!entry || !entry.reveal || entry.reveal.action === "rebuild-low-support") return null;
  const btn = htmlEl("button", entry.reveal.label, className || "link-code");
  btn.type = "button";
  btn.title = entry.reveal.description
    ? entry.reveal.label + " (" + entry.reveal.description + ")"
    : entry.reveal.label;
  btn.addEventListener("click", function () { applyLedgerReveal(entry); });
  return btn;
}

function appendLedgerItem(list, ledger) {
  if (!ledger || !ledger.entries || !ledger.entries.length) return;
  const li = htmlEl("li", null, "hidden-ledger");
  li.appendChild(htmlEl("strong", "Hidden from view: "));
  ledger.entries.forEach(function (entry, idx) {
    if (idx) li.appendChild(document.createTextNode("; "));
    const text = ledger.entries.length && entry.reason === "low-support"
      ? V.ledgerEntryText(entry)
      : V.ledgerEntryText(entry, { omitReveal: true });
    li.appendChild(document.createTextNode(text));
    if (entry.reveal && entry.reveal.action !== "rebuild-low-support") {
      li.appendChild(document.createTextNode(" "));
      const btn = ledgerRevealButton(entry);
      if (btn) li.appendChild(btn);
    }
  });
  li.appendChild(document.createTextNode("."));
  list.appendChild(li);
}

function edgeKey(edge) {
  return V.edgeKey(edge);
}

function nodeLabel(node) {
  return node.label || node.qualified_name || node.id;
}

function nodeDisplayName(node) {
  return node.qualified_name || node.label || node.id;
}

function readerLabelsForPartition(part) {
  const list = (currentLayer().nodes || []).slice();
  const seen = new Set(list.map(function (n) { return n.id; }));
  for (const n of ((part && part.nodes) || [])) {
    if (!seen.has(n.id)) {
      seen.add(n.id);
      list.push(n);
    }
  }
  return V.readerLabels(list, state.layer);
}

function sortByShareMove(nodes) {
  const c = modelCtx();
  return nodes.slice().sort(function (a, b) { return V.compareNodes(c, a, b); });
}

function fileGroups(nodes) {
  const c = modelCtx();
  const groups = new Map();
  for (const n of nodes) {
    if (n.stdlib) continue;
    const file = V.nodeFileKey(n);
    let g = groups.get(file);
    if (!g) {
      g = { file: file, count: 0, score: 0, topNode: n };
      groups.set(file, g);
    }
    g.count += 1;
    const move = Math.abs(V.shareDeltaPct(c, n.weight_base, n.weight_target));
    g.score += move;
    if (Math.abs(V.shareDeltaPct(c, n.weight_base, n.weight_target)) >
        Math.abs(V.shareDeltaPct(c, g.topNode.weight_base, g.topNode.weight_target))) {
      g.topNode = n;
    }
  }
  return Array.from(groups.values()).sort(function (a, b) {
    if (b.score !== a.score) return b.score - a.score;
    if (b.count !== a.count) return b.count - a.count;
    return a.file < b.file ? -1 : a.file > b.file ? 1 : 0;
  });
}

function topFileGroups() {
  return fileGroups(V.filteredSymbolNodes(symbolLayer(), state)).slice(0, 3);
}

function sameFiles(a, b) {
  const x = (a || []).slice().sort();
  const y = (b || []).slice().sort();
  if (x.length !== y.length) return false;
  for (let i = 0; i < x.length; i++) {
    if (x[i] !== y[i]) return false;
  }
  return true;
}

function clearFileFilter() {
  state.fileFilter = [];
  state.selected = null;
  state.selectedEdge = null;
  state.lastLayoutKey = null;
  clearPromotions();
  syncControls();
  render();
}

function showOnlyFiles(files) {
  const list = (files || []).filter(Boolean);
  if (!list.length) return;
  if (state.layer !== "symbol" && applicable.indexOf("symbol") >= 0) {
    state.layer = "symbol";
    state.topN = 40;
    state.minEdgeWeight = 0;
    state.view = { x: 0, y: 0, k: 1 };
  }
  state.fileFilter = list.slice();
  state.focus = "";
  state.selected = null;
  state.selectedEdge = null;
  state.lastLayoutKey = null;
  clearPromotions();
  syncControls();
  render();
}

function edgeDisplayEndpoint(id) {
  const parts = String(id).split("::");
  if (parts.length >= 2) {
    const comp = parts[0].split(":").pop() || parts[0];
    return comp + "/" + parts.slice(1).join("::");
  }
  return id;
}

function triageEdgeWeight(e) {
  return Math.max(Number(e.weight_base) || 0, Number(e.weight_target) || 0);
}

function appendCoverageBriefLine(list) {
  if (!hasCoverage()) return;
  const cov = (summary && summary.coverage) || {};
  const sideBits = [];
  if (cov.base) sideBits.push(V.coverageTotalsText("base", cov.base));
  if (cov.target) sideBits.push(V.coverageTotalsText("target", cov.target));
  let uncovered = 0;
  let partial = 0;
  for (const n of V.filteredSymbolNodes(symbolLayer(), state)) {
    const status = V.nodeCoverageStatus(n);
    if (status === "uncovered") uncovered++;
    else if (status === "partial") partial++;
  }
  const covLine = htmlEl("li");
  covLine.appendChild(document.createTextNode(
    "Coverage: " + (sideBits.join(" · ") || "no totals") +
    " · " + uncovered + " uncovered, " + partial + " partial symbol(s); edge coverage derived from endpoint line coverage."
  ));
  list.appendChild(covLine);
}

function renderFiles() {
  const list = document.getElementById("files-list");
  const note = document.getElementById("files-note");
  clear(list);
  note.textContent = "symbol layer";
  const groups = topFileGroups();
  if (!groups.length) {
    const li = htmlEl("li");
    li.appendChild(htmlEl("span", "none from observed symbol deltas.", "muted"));
    list.appendChild(li);
    return;
  }
  groups.forEach(function (g) {
    const li = htmlEl("li");
    const code = htmlEl("button", g.file, "link-code");
    code.type = "button";
    code.title = "Select the top shifted symbol in this file";
    code.addEventListener("click", function () {
      if (g.topNode) selectSymbolNode(g.topNode.id);
    });
    li.appendChild(code);
    li.appendChild(document.createTextNode(" (" + g.count + " shift" + (g.count === 1 ? "" : "s") +
      ", " + g.score.toFixed(2) + " pp abs)"));
    list.appendChild(li);
  });
  const files = groups.map(function (g) { return g.file; });
  const active = sameFiles(state.fileFilter, files);
  const action = htmlEl("li");
  const btn = htmlEl("button", active ? "Clear file filter" : "Show only these files", "link-code");
  btn.type = "button";
  btn.title = active
    ? "Clear the file filter and show every file again"
    : "Filter the graph to nodes and edges in " + files.join(", ");
  btn.addEventListener("click", function () {
    if (active) clearFileFilter();
    else showOnlyFiles(files);
  });
  action.appendChild(btn);
  list.appendChild(action);
}

function renderBrief() {
  const list = document.getElementById("brief-list");
  const note = document.getElementById("brief-note");
  clear(list);
  if (!applicable.length) {
    note.textContent = "";
    const emptyModel = { layer: "symbol", nodes: [], edges_added: [], edges_removed: [] };
    const emptyLedger = ledgerFor(emptyModel, symbolViewState(), V.partitionLayer(emptyModel, symbolViewState(), modelCtx()));
    const lowOnly = emptyLedger.entries.some(function (e) { return e.reason === "low-support"; });
    list.appendChild(htmlEl("li", lowOnly ? V.noSignificantChangesText({}, defaults) : V.noSignificantChangesText(summary, defaults)));
    appendLedgerItem(list, emptyLedger);
    appendCoverageBriefLine(list);
    return;
  }
  const c = modelCtx();
  const unit = V.weightUnit(model.inputs);
  const part = symbolPartition();
  const info = V.summarizeLayer(part);
  const briefLedger = symbolLedger(part);
  const realNodes = part.nodes.filter(function (n) { return n.kind !== "residual" && !n.is_context; });
  const nodes = sortByShareMove(realNodes);
  const allSymbolNodes = V.filteredSymbolNodes(symbolLayer(), state);
  const materialityOn = state.materialOnly && state.materialityPct > 0;
  const hiddenThing = info.foldedNodes + info.foldedEdges;
  note.textContent = "symbol layer";

  const topology = htmlEl("li");
  if (nodes.length === 0 && materialityOn && info.foldedNodes > 0) {
    topology.appendChild(document.createTextNode(
      "Runtime topology: 0 symbol shifts at or above " + state.materialityPct + "% materiality. "
    ));
    const showBtn = htmlEl("button", "Show all deltas", "link-code");
    showBtn.type = "button";
    showBtn.addEventListener("click", showAllDeltas);
    topology.appendChild(showBtn);
    topology.appendChild(document.createTextNode("."));
  } else {
    topology.appendChild(document.createTextNode(
      "Runtime topology: " + nodes.length + " material symbol shift(s) (" +
      info.added + " added, " + info.removed + " removed, " + info.changed + " changed) with " +
      info.edgesAdded + " newly hot and " + info.edgesRemoved + " removed symbol edge(s)."
    ));
    if (materialityOn) {
      if (hiddenThing > 0) {
        topology.appendChild(document.createTextNode(
          " " + info.residualCount + " residual node(s) hold below-threshold deltas."
        ));
      } else {
        topology.appendChild(document.createTextNode(
          " Materiality: ≥" + state.materialityPct + "% of total " + unit + " for node and edge deltas."
        ));
      }
    }
  }
  list.appendChild(topology);
  appendLedgerItem(list, briefLedger);

  const topLine = htmlEl("li");
  let topSource = nodes;
  let hiddenTop = false;
  if (!topSource.length && materialityOn && info.foldedNodes > 0) {
    topSource = allSymbolNodes.slice().sort(function (a, b) {
      const da = Math.abs(V.shareDeltaPct(c, a.weight_base, a.weight_target));
      const db = Math.abs(V.shareDeltaPct(c, b.weight_base, b.weight_target));
      return db - da || V.compareNodes(c, a, b);
    });
    hiddenTop = true;
  }
  topLine.appendChild(document.createTextNode(
    hiddenTop
      ? "Below-threshold deltas (hidden in graph at ≥" + state.materialityPct + "%): "
      : "Top normalized deltas (share of total " + unit + "; pp = percentage points): "
  ));
  if (!topSource.length) {
    topLine.appendChild(htmlEl("span", "none with the current filters.", "muted"));
  } else {
    topSource.slice(0, 3).forEach(function (n, idx) {
      if (idx) topLine.appendChild(document.createTextNode("; "));
      const link = htmlEl("button", nodeDisplayName(n), "link-code");
      link.type = "button";
      link.title = "Select in graph";
      link.addEventListener("click", function () { selectSymbolNode(n.id); });
      topLine.appendChild(link);
      const sampling = V.samplingText("node", "symbol", model, n);
      topLine.appendChild(document.createTextNode(" " + V.shareMoveText(c, n.weight_base, n.weight_target) +
        " (" + V.signedInt((Number(n.weight_target) || 0) - (Number(n.weight_base) || 0)) + " " + unit + ")" +
        (sampling ? " · " + sampling : "")));
    });
    topLine.appendChild(document.createTextNode("."));
    if (hiddenTop) {
      topLine.appendChild(document.createTextNode(" "));
      const showBtn = htmlEl("button", "Show all deltas", "link-code");
      showBtn.type = "button";
      showBtn.addEventListener("click", showAllDeltas);
      topLine.appendChild(showBtn);
      topLine.appendChild(document.createTextNode("."));
    }
  }
  list.appendChild(topLine);
  appendCoverageBriefLine(list);
}

function makeTriageTable(headers, rows) {
  const table = htmlEl("table");
  const thead = htmlEl("thead");
  const hr = htmlEl("tr");
  for (const h of headers) {
    const th = htmlEl("th", h.label, h.num ? "num" : "");
    hr.appendChild(th);
  }
  thead.appendChild(hr);
  table.appendChild(thead);
  const tbody = htmlEl("tbody");
  for (const row of rows) {
    const tr = htmlEl("tr", null, "clickable" + (row.selected ? " selected" : ""));
    tr.tabIndex = 0;
    tr.setAttribute("role", "button");
    if (row.label) tr.setAttribute("aria-label", row.label);
    const labelBits = [];
    for (const cell of row.cells) {
      const td = htmlEl("td", null, cell.num ? "num" : "");
      if (cell.node) {
        td.appendChild(cell.node);
        labelBits.push(cell.node.textContent || "");
      } else {
        td.textContent = cell.text;
        labelBits.push(cell.text || "");
      }
      if (cell.title) td.title = cell.title;
      tr.appendChild(td);
    }
    if (!row.label) tr.setAttribute("aria-label", labelBits.join(" ").trim());
    tr.addEventListener("click", row.onClick);
    tr.addEventListener("keydown", function (ev) {
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        row.onClick();
      }
    });
    tbody.appendChild(tr);
  }
  table.appendChild(tbody);
  return table;
}

function shareMoveCell(moveText, samplingText) {
  const span = htmlEl("span");
  span.appendChild(htmlEl("span", moveText));
  if (samplingText) span.appendChild(htmlEl("span", samplingText, "triage-interval"));
  return span;
}

function renderTriage() {
  const body = document.getElementById("triage-body");
  const note = document.getElementById("triage-note");
  clear(body);
  if (!applicable.length) {
    note.textContent = "";
    body.appendChild(htmlEl("p", "No deltas to triage.", "triage-empty"));
    return;
  }
  const c = modelCtx();
  const unit = V.weightUnit(model.inputs);
  const part = symbolPartition();
  const info = V.summarizeLayer(part);
  const realNodes = part.nodes.filter(function (n) { return n.kind !== "residual" && !n.is_context; });
  const nodes = sortByShareMove(realNodes);
  const edgesAdded = part.materialEdges.filter(function (e) { return e.added; }).slice().sort(function (a, b) {
    const wa = triageEdgeWeight(a), wb = triageEdgeWeight(b);
    if (wb !== wa) return wb - wa;
    return (a.from + "->" + a.to) < (b.from + "->" + b.to) ? -1 : 1;
  });
  const ledger = symbolLedger(part);
  const hiddenBits = ledger.entries
    .filter(function (e) { return e.reason === "hidden-tests" || e.reason === "materiality"; })
    .map(function (e) { return V.ledgerEntryText(e, { omitReveal: true }); });
  hiddenBits.push("symbol layer");
  note.textContent = hiddenBits.join(" · ") + " · click or press Enter on a row to select it in the graph";

  const grid = htmlEl("div", null, "triage-grid");
  const left = htmlEl("div", null, "triage-block");
  left.appendChild(htmlEl("h3", "Top normalized symbol shifts" + (nodes.length ? " (" + nodes.length + ")" : "")));
  if (!nodes.length) {
    const emptyP = htmlEl("p", "No material symbol shifts above the current filters.", "triage-empty");
    if (state.materialOnly && state.materialityPct > 0 && info.foldedNodes > 0) {
      emptyP.appendChild(document.createTextNode(" " + info.foldedNodes + " delta(s) hidden below " + state.materialityPct + "%."));
      emptyP.appendChild(document.createTextNode(" "));
      const showBtn = htmlEl("button", "Show all deltas", "link-code");
      showBtn.type = "button";
      showBtn.addEventListener("click", showAllDeltas);
      emptyP.appendChild(showBtn);
    }
    left.appendChild(emptyP);
  } else {
    const rows = nodes.slice(0, 10).map(function (n) {
      const selected = state.layer === "symbol" && state.selected === n.id && !state.selectedEdge;
      const sampling = V.samplingText("node", "symbol", model, n);
      return {
        selected: selected,
        cells: [
          { node: badge(n.change) },
          { text: n.qualified_name || n.label || n.id, title: n.id },
          {
            node: shareMoveCell(V.shareMoveText(c, n.weight_base, n.weight_target), sampling),
            num: true,
            title: V.weightSummary(c, n.weight_base, n.weight_target, unit)
          },
          { text: V.signedInt((Number(n.weight_target) || 0) - (Number(n.weight_base) || 0)), num: true, title: "raw " + unit + " delta" }
        ],
        onClick: function () { selectSymbolNode(n.id); }
      };
    });
    left.appendChild(makeTriageTable([
      { label: "Δ" }, { label: "Symbol" }, { label: "Share of " + unit, num: true }, { label: unit === "samples" ? "Samples" : "Weight", num: true }
    ], rows));
  }
  grid.appendChild(left);

  const right = htmlEl("div", null, "triage-block");
  right.appendChild(htmlEl("h3", "Newly hot edges" + (edgesAdded.length ? " (" + edgesAdded.length + " added)" : "")));
  if (!edgesAdded.length) {
    right.appendChild(htmlEl("p", "No new material symbol edges under the current filters.", "triage-empty"));
  } else {
    const rows = edgesAdded.slice(0, 8).map(function (e) {
      const sampling = V.samplingText("edge", "symbol", model, e);
      const weightText = V.fmtInt(e.weight_target) + " (" + V.shareText(c, e.weight_target, "target") + ")";
      return {
        selected: state.layer === "symbol" && state.selectedEdge === edgeKey(e),
        cells: [
          { node: badge("added") },
          { text: edgeDisplayEndpoint(e.from) + " → " + edgeDisplayEndpoint(e.to), title: e.from + " → " + e.to },
          {
            node: shareMoveCell(weightText, sampling),
            num: true,
            title: V.weightSummary(c, e.weight_base, e.weight_target, unit)
          }
        ],
        onClick: function () { selectSymbolEdge(e); }
      };
    });
    right.appendChild(makeTriageTable([
      { label: "Δ" }, { label: "From → To" }, { label: "Weight (share)", num: true }
    ], rows));
  }
  if (info.foldedEdges > 0) {
    const foldedP = htmlEl("p", info.foldedEdges + " more edge delta(s) folded into residual nodes at the symbol layer.", "triage-empty");
    if (state.materialOnly && state.materialityPct > 0) {
      foldedP.appendChild(document.createTextNode(" "));
      const showBtn = htmlEl("button", "Show all deltas", "link-code");
      showBtn.type = "button";
      showBtn.addEventListener("click", showAllDeltas);
      foldedP.appendChild(showBtn);
    }
    right.appendChild(foldedP);
  }
  grid.appendChild(right);
  body.appendChild(grid);
}

function selectionTargets(nodeId, edge) {
  if (edge) return [edge.from, edge.to];
  return [nodeId];
}

function selectItemInLayer(targetLayer, nodeId, edge) {
  if (state.layer !== targetLayer) {
    state.layer = targetLayer;
    state.focus = "";
    state.fileFilter = [];
    clearPromotions();
  }
  if (state.focus && nodeId && !V.matchesFocus(nodeId, state.focus)) {
    state.focus = "";
    clearPromotions();
  }
  if (state.focus && edge && !(V.matchesFocus(edge.from, state.focus) && V.matchesFocus(edge.to, state.focus))) {
    state.focus = "";
    clearPromotions();
  }
  if (state.fileFilter && state.fileFilter.length) {
    const layerNodes = ((model.layers && model.layers[targetLayer] && model.layers[targetLayer].nodes) || []);
    const allowed = new Set(state.fileFilter);
    const nodeById = new Map(layerNodes.map(function (n) { return [n.id, n]; }));
    const outside = function (id) {
      const n = nodeById.get(id);
      return !n || !allowed.has(V.nodeFileKey(n));
    };
    if (targetLayer !== "symbol" ||
        (nodeId && outside(nodeId)) ||
        (edge && (outside(edge.from) || outside(edge.to)))) {
      state.fileFilter = [];
      clearPromotions();
    }
  }
  if (nodeId) state.promotedNodes.add(nodeId);
  if (edge) {
    state.promotedEdges.add(edgeKey(edge));
    state.selected = edge.from;
    state.selectedEdge = edgeKey(edge);
  } else {
    state.selected = nodeId;
    state.selectedEdge = null;
  }
  if (state.topN === 0 && targetLayer === "symbol") state.topN = 40;
  state.zoomTo = selectionTargets(nodeId, edge);
  state.detailsCollapsed = false;
  syncControls();
  render();
}

function selectSymbolNode(id) {
  if (!applicable.length) return;
  if (applicable.indexOf("symbol") >= 0) selectItemInLayer("symbol", id, null);
}

function selectSymbolEdge(e) {
  if (applicable.indexOf("symbol") >= 0) selectItemInLayer("symbol", e.from, e);
}

function selectActiveNode(id) {
  selectItemInLayer(state.layer, id, null);
}

function selectActiveEdge(e) {
  selectItemInLayer(state.layer, e.from, e);
}

function renderToolbar() {
  const layerBox = document.getElementById("layer-buttons");
  clear(layerBox);
  applicable.forEach(function (layer) {
    const btn = htmlEl("button", layer);
    btn.type = "button";
    if (layer === state.layer) btn.className = "active";
    btn.setAttribute("aria-pressed", String(layer === state.layer));
    btn.setAttribute("aria-label", "Show " + layer + " layer");
    btn.addEventListener("click", function () {
      state.layer = layer;
      state.focus = "";
      state.fileFilter = [];
      state.selected = null;
      state.selectedEdge = null;
      state.view = { x: 0, y: 0, k: 1 };
      state.lastLayoutKey = null;
      state.topN = layer === "symbol" ? 40 : 0;
      state.minEdgeWeight = 0;
      clearPromotions();
      syncControls();
      render();
    });
    layerBox.appendChild(btn);
  });

  const chip = document.getElementById("focus-chip");
  clear(chip);
  if (state.focus) {
    const span = htmlEl("span", null, "chip");
    span.appendChild(htmlEl("span", "focus: " + state.focus));
    const clearBtn = htmlEl("button", "×");
    clearBtn.type = "button";
    clearBtn.title = "Clear focus";
    clearBtn.setAttribute("aria-label", "Clear focus");
    clearBtn.addEventListener("click", function () {
      state.focus = "";
      state.selected = null;
      state.selectedEdge = null;
      state.lastLayoutKey = null;
      clearPromotions();
      render();
    });
    span.appendChild(clearBtn);
    chip.appendChild(span);
  }

  const fileChip = document.getElementById("file-chip");
  if (fileChip) {
    clear(fileChip);
    if (state.fileFilter && state.fileFilter.length) {
      const span = htmlEl("span", null, "chip");
      const label = state.fileFilter.length === 1
        ? state.fileFilter[0]
        : state.fileFilter.length + " files";
      const text = htmlEl("span", "files: " + label);
      text.title = state.fileFilter.join(", ");
      span.appendChild(text);
      const clearBtn = htmlEl("button", "×");
      clearBtn.type = "button";
      clearBtn.title = "Clear file filter";
      clearBtn.setAttribute("aria-label", "Clear file filter");
      clearBtn.addEventListener("click", clearFileFilter);
      span.appendChild(clearBtn);
      fileChip.appendChild(span);
    }
  }

  const sampleChip = document.getElementById("sample-chip");
  if (sampleChip) {
    const unit = V.weightUnit(model.inputs);
    sampleChip.textContent = V.fmtInt(summary.base_samples || 0) + " → " +
      V.fmtInt(summary.target_samples || 0) + " " + unit;
    const bp = (model.inputs && model.inputs.base_profile) || "base";
    const tp = (model.inputs && model.inputs.target_profile) || "target";
    sampleChip.title = bp.split("/").pop() + " → " + tp.split("/").pop() +
      " · " + V.fmtInt(summary.base_stacks || 0) + "→" + V.fmtInt(summary.target_stacks || 0) + " stacks";
  }

  const status = document.getElementById("status");
  status.textContent = statusText();
}

function provenanceCaveat() {
  const s = summary || {};
  const inputs = model.inputs || {};
  const parts = [];
  parts.push("Sampled folded-profile caveat: unresolved/inlined frames are dropped and sample weights depend on capture duration/scheduling; weight changes alone are not edge deltas.");
  if (inputs.base_format || inputs.target_format) {
    parts.push("resolved symbol index: base " + V.fmtInt(s.base_ctags_symbols || 0) + " symbols, target " + V.fmtInt(s.target_ctags_symbols || 0) + " symbols.");
    if (inputs.base_format) parts.push("Base format: " + inputs.base_format + ", ctags used: " + (inputs.base_ctags_used ? "yes" : "no") + ".");
    if (inputs.target_format) parts.push("Target format: " + inputs.target_format + ", ctags used: " + (inputs.target_ctags_used ? "yes" : "no") + ".");
  } else {
    parts.push("ctags coverage: base " + V.fmtInt(s.base_ctags_symbols || 0) + " symbols, target " + V.fmtInt(s.target_ctags_symbols || 0) + " symbols.");
  }
  if (s.base_frames || s.target_frames) {
    parts.push("Resolved profile frames: base " + V.fmtInt(s.base_resolved_frames || 0) + "/" + V.fmtInt(s.base_frames || 0) +
      ", target " + V.fmtInt(s.target_resolved_frames || 0) + "/" + V.fmtInt(s.target_frames || 0) + ".");
  }
  if (s.stdlib) {
    parts.push("Standard library (Rust std, core, alloc, proc_macro) functions collapse per library into one synthetic symbol before graph aggregation; raw member symbols stay listed on the symbol node.");
  }
  if (inputs.base_capture) parts.push("Base capture: " + inputs.base_capture);
  if (inputs.target_capture) parts.push("Target capture: " + inputs.target_capture);
  if (hasCoverage()) {
    const cov = (summary && summary.coverage) || {};
    if (cov.base) {
      parts.push("Base coverage: " + V.coverageTotalsText("", cov.base) + ", " +
        V.fmtInt(cov.base.matched_files || 0) + " matched / " +
        V.fmtInt(cov.base.unmatched_files || 0) + " unmatched file(s).");
    }
    if (cov.target) {
      parts.push("Target coverage: " + V.coverageTotalsText("", cov.target) + ", " +
        V.fmtInt(cov.target.matched_files || 0) + " matched / " +
        V.fmtInt(cov.target.unmatched_files || 0) + " unmatched file(s).");
    }
    if (inputs.base_coverage) parts.push("Base coverage input: " + inputs.base_coverage);
    if (inputs.target_coverage) parts.push("Target coverage input: " + inputs.target_coverage);
    parts.push("Edge coverage is derived from endpoint line coverage, not call/branch coverage.");
  }
  parts.push("Sampling intervals: approximate 95% intervals apply only to count-like symbol-layer share moves (Wilson per-side intervals with the Newcombe difference method). They assume independent samples, can understate correlated stack autocorrelation, and cannot be used with timed or arbitrary weights; they are not run-to-run stability.");
  return parts.join(" ");
}

function statusText() {
  if (!applicable.length) return V.noSignificantChangesText(summary, defaults);
  const data = currentPartition();
  const bits = [state.layer + " layer"];
  const nodeText = data.counts.materialNodeCount +
    (data.counts.contextNodeCount ? " + " + data.counts.contextNodeCount + " context" : "") +
    (data.counts.residualCount ? " + " + data.counts.residualCount + " residual" : "") +
    " of " + data.counts.rawNodes + " node deltas";
  bits.push(nodeText);
  bits.push(data.counts.materialEdgeCount + " edges");
  if (state.selected) {
    const selectedNode = data.nodes.find(function (n) { return n.id === state.selected; });
    bits.push("selected " + V.truncate(selectedNode ? (selectedNode.label || nodeDisplayName(selectedNode)) : state.selected, 42));
  }
  const ledger = currentLedger(data);
  const hidden = ledger.entries.filter(function (e) { return !e.informational && e.count > 0; });
  const hasFocusEntry = hidden.some(function (e) { return e.reason === "focus"; });
  if (state.focus && !hasFocusEntry) bits.push("focus " + state.focus);
  const hasFileEntry = hidden.some(function (e) { return e.reason === "file-filter"; });
  if (state.fileFilter && state.fileFilter.length && !hasFileEntry) {
    bits.push("files: " + state.fileFilter.length);
  }
  if (hidden.length) {
    bits.push("hidden: " + hidden.map(function (e) { return V.ledgerEntryText(e, { omitReveal: true }); }).join("; "));
  }
  return bits.join(" · ");
}

function addKv(parent, label, value) {
  const p = htmlEl("p", null, "kv");
  p.appendChild(htmlEl("strong", label + ": "));
  if (value instanceof Node) p.appendChild(value);
  else p.appendChild(htmlEl("span", value));
  parent.appendChild(p);
}

function renderMetricRows(parent, rows) {
  for (const row of rows || []) {
    if (row.label === "Suppression") {
      const p = htmlEl("p", null, "kv");
      p.appendChild(htmlEl("strong", row.label + ": "));
      p.appendChild(htmlEl("span", row.value, "badge suppressed"));
      parent.appendChild(p);
    } else {
      addKv(parent, row.label, row.value);
    }
  }
}

function incidentRawEdges(layerModel, nodeId) {
  const out = [];
  const nodeMap = new Map((layerModel.nodes || []).map(function (n) { return [n.id, n]; }));
  for (const e of (layerModel.edges_added || [])) {
    if (e.from !== nodeId && e.to !== nodeId) continue;
    const viewEdge = Object.assign({}, e, { added: true, change: "added" });
    if (state.hideTests) {
      const a = nodeMap.get(e.from), b = nodeMap.get(e.to);
      if ((a && a.is_test) || (b && b.is_test)) continue;
    }
    if (state.coverageOnly && !V.passesCoverageFilter(V.edgeCoverageStatus(e), state.coverageOnly)) continue;
    if (!V.edgeKindEnabled(viewEdge, state)) continue;
    out.push({ edge: e, added: true });
  }
  for (const e of (layerModel.edges_removed || [])) {
    if (e.from !== nodeId && e.to !== nodeId) continue;
    const viewEdge = Object.assign({}, e, { added: false, change: "removed" });
    if (state.hideTests) {
      const a = nodeMap.get(e.from), b = nodeMap.get(e.to);
      if ((a && a.is_test) || (b && b.is_test)) continue;
    }
    if (state.coverageOnly && !V.passesCoverageFilter(V.edgeCoverageStatus(e), state.coverageOnly)) continue;
    if (!V.edgeKindEnabled(viewEdge, state)) continue;
    out.push({ edge: e, added: false });
  }
  return out;
}

function edgeSuppressed(e) {
  if (e && e.suppressed) return true;
  const materialityOn = state.materialOnly && Number(state.materialityPct) > 0;
  return materialityOn && V.edgeSharePct(modelCtx(), e) < Number(state.materialityPct);
}

function renderResidualDetails(el, residual) {
  const h = htmlEl("h2");
  h.appendChild(htmlEl("code", residual.label));
  h.appendChild(badge("context"));
  el.appendChild(h);
  renderMetricRows(el, V.nodeMetricRows(residual, layerCtx(), model));

  if (residual.suppressedNodes.length) {
    el.appendChild(htmlEl("h3", "Suppressed node deltas (" + residual.suppressedNodes.length + ")"));
    const ul = htmlEl("ul");
    for (const item of residual.suppressedNodes) {
      const li = htmlEl("li");
      const btn = htmlEl("button", null, "edge-link");
      btn.type = "button";
      btn.title = "Promote this node delta";
      btn.appendChild(badge(item.change || "changed"));
      btn.appendChild(document.createTextNode(" " + item.label));
      if (item.file) {
        const loc = item.file + (item.line ? ":" + item.line : "");
        btn.appendChild(htmlEl("span", " · " + loc, "muted"));
      }
      btn.appendChild(htmlEl("span", " · " + item.sharePct.toFixed(2) + "%", "muted"));
      btn.addEventListener("click", function () { selectActiveNode(item.id); });
      li.appendChild(btn);
      ul.appendChild(li);
    }
    el.appendChild(ul);
  }

  if (residual.suppressedEdges.length) {
    el.appendChild(htmlEl("h3", "Suppressed edge deltas (" + residual.suppressedEdges.length + ")"));
    const ul = htmlEl("ul");
    for (const item of residual.suppressedEdges) {
      const li = htmlEl("li");
      const change = item.change || (item.added ? "added" : "removed");
      const btn = htmlEl("button", null, "edge-link " + (item.added ? "edge-added" : "edge-removed"));
      btn.type = "button";
      btn.title = "Promote this edge delta";
      btn.appendChild(badge(change));
      const fromLabel = item.from_label || item.from;
      const toLabel = item.to_label || item.to;
      btn.appendChild(document.createTextNode(" " + fromLabel + " → " + toLabel));
      if (item.fromSource || item.toSource) {
        const src = (item.fromSource || "unknown") + " → " + (item.toSource || "unknown");
        btn.appendChild(htmlEl("span", " · " + src, "muted"));
      }
      btn.appendChild(htmlEl("span", " · " + item.sharePct.toFixed(2) + "%", "muted"));
      btn.addEventListener("click", function () { selectActiveEdge(item); });
      li.appendChild(btn);
      ul.appendChild(li);
    }
    el.appendChild(ul);
  }
}

function renderEdgeDetails(el, edge) {
  const ctx = layerCtx();
  const h = htmlEl("h2");
  h.appendChild(htmlEl("code", edge.from + " → " + edge.to));
  h.appendChild(badge(edge.added ? "added" : "removed"));
  el.appendChild(h);
  const suppressed = edgeSuppressed(edge) || !!edge.suppressed;
  const edgeView = Object.assign({}, edge, { suppressed: suppressed });
  renderMetricRows(el, V.edgeMetricRows(edgeView, ctx, model, currentLayer().nodes));
}

function overviewLegend() {
  const legend = htmlEl("div", null, "legend-row");
  const items = [
    ["added", "#d1fae5", "#059669"],
    ["removed", "#fee2e2", "#dc2626"],
    ["changed", "#fef3c7", "#d97706"],
    ["context", "#f1f5f9", "#64748b"]
  ];
  for (const item of items) {
    const span = htmlEl("span");
    const dot = htmlEl("span", null, "legend-dot");
    dot.style.background = item[1];
    dot.style.border = "1px solid " + item[2];
    span.appendChild(dot);
    span.appendChild(document.createTextNode(item[0]));
    legend.appendChild(span);
  }
  if (hasCoverage()) {
    const coverageItems = [
      ["coverage covered", "covered"],
      ["coverage partial", "partial"],
      ["coverage uncovered", "uncovered"],
      ["coverage unknown", "unknown"]
    ];
    for (const item of coverageItems) {
      const cc = coverageColors(item[1]);
      const span = htmlEl("span");
      const dot = htmlEl("span", null, "legend-dot");
      dot.style.background = cc.fill;
      dot.style.border = "1px solid " + cc.stroke;
      span.appendChild(dot);
      span.appendChild(document.createTextNode(item[0]));
      legend.appendChild(span);
    }
    const markerItems = [
      ["cov ✓", "covered"],
      ["cov ◐", "partial"],
      ["cov ✗", "uncovered"],
      ["cov ?", "unknown"]
    ];
    for (const item of markerItems) {
      const span = htmlEl("span", null, "edge-coverage");
      span.textContent = item[0] + " " + item[1];
      legend.appendChild(span);
    }
  }
  return legend;
}

function renderDetails() {
  const el = document.getElementById("details");
  clear(el);
  const part = currentPartition();
  if (state.selected || state.selectedEdge) {
    const back = htmlEl("button", "← Back to overview", "back-btn");
    back.type = "button";
    back.addEventListener("click", function () {
      clearSelection();
      render();
    });
    el.appendChild(back);
  }
  if (state.selectedEdge) {
    const found = part.edges.find(function (e) { return edgeKey(e) === state.selectedEdge; });
    if (found) {
      renderEdgeDetails(el, found);
      return;
    }
  }
  if (!state.selected) {
    el.appendChild(htmlEl("h2", "Overview"));
    const s = summary || {};
    const unit = V.weightUnit(model.inputs);
    el.appendChild(htmlEl("h3", "Profile summary"));
    el.appendChild(htmlEl("p",
      "Base: " + V.fmtInt(s.base_stacks || 0) + " stack(s), " + V.fmtInt(s.base_samples || 0) +
      " " + unit + ", " + V.fmtInt(s.base_frames || 0) + " frames resolved " + V.fmtInt(s.base_resolved_frames || 0) +
      ", " + V.fmtInt(s.base_symbols || 0) + " symbols, " + V.fmtInt(s.base_edges || 0) + " edges."));
    el.appendChild(htmlEl("p",
      "Target: " + V.fmtInt(s.target_stacks || 0) + " stack(s), " + V.fmtInt(s.target_samples || 0) +
      " " + unit + ", " + V.fmtInt(s.target_frames || 0) + " frames resolved " + V.fmtInt(s.target_resolved_frames || 0) +
      ", " + V.fmtInt(s.target_symbols || 0) + " symbols, " + V.fmtInt(s.target_edges || 0) + " edges."));
    if (s.stdlib) {
      const st = s.stdlib;
      el.appendChild(htmlEl("p",
        "Stdlib: base " + V.fmtInt(st.base_members || 0) + " members in " +
        V.fmtInt(st.base_libraries || 0) + " libraries, collapsed graph " +
        V.fmtInt(st.base_collapsed_symbols || 0) + " symbols / " +
        V.fmtInt(st.base_collapsed_edges || 0) + " edges; target " +
        V.fmtInt(st.target_members || 0) + " members in " +
        V.fmtInt(st.target_libraries || 0) + " libraries, collapsed graph " +
        V.fmtInt(st.target_collapsed_symbols || 0) + " symbols / " +
        V.fmtInt(st.target_collapsed_edges || 0) + " edges."));
    }
    const filteredNodes = V.filteredSymbolNodes(symbolLayer(), state);
    const filteredEdges = V.filteredSymbolEdges(symbolLayer(), state);
    const symAdded = filteredNodes.filter(function (n) { return n.change === "added"; }).length;
    const symRemoved = filteredNodes.filter(function (n) { return n.change === "removed"; }).length;
    const symChanged = filteredNodes.filter(function (n) { return n.change !== "added" && n.change !== "removed"; }).length;
    const edgeAdded = filteredEdges.filter(function (e) { return e.added; }).length;
    const edgeRemoved = filteredEdges.filter(function (e) { return !e.added; }).length;
    el.appendChild(htmlEl("p",
      "Symbol deltas: +" + symAdded + " added, −" +
      symRemoved + " removed, ~" +
      symChanged + " changed · Edges: +" +
      edgeAdded + " / −" + edgeRemoved));
    const testEntry = symbolLedger().entries.find(function (e) { return e.reason === "hidden-tests"; });
    const hidden = testEntry || hiddenTestCorpus();
    if (state.hideTests && (hidden.count !== undefined ? hidden.count : hidden.nodeCount) > 0) {
      el.appendChild(htmlEl("p", "Hidden tests: " + hiddenTestNote(hidden) + " (uncheck Hide tests/benches to include).", "muted"));
    }
    if (hasCoverage()) {
      el.appendChild(htmlEl("h3", "Coverage summary"));
      const cov = s.coverage || {};
      if (cov.base) {
        el.appendChild(htmlEl("p",
          "Base: " + V.coverageTotalsText("", cov.base) + ", " +
          V.fmtInt(cov.base.matched_files || 0) + " matched, " +
          V.fmtInt(cov.base.unmatched_files || 0) + " unmatched file(s)."));
      } else {
        el.appendChild(htmlEl("p", "Base: no coverage report supplied.", "muted"));
      }
      if (cov.target) {
        el.appendChild(htmlEl("p",
          "Target: " + V.coverageTotalsText("", cov.target) + ", " +
          V.fmtInt(cov.target.matched_files || 0) + " matched, " +
          V.fmtInt(cov.target.unmatched_files || 0) + " unmatched file(s)."));
      } else {
        el.appendChild(htmlEl("p", "Target: no coverage report supplied.", "muted"));
      }
      el.appendChild(htmlEl("p",
        "Edge coverage status is derived from endpoint line coverage (target for added edges, base for removed edges).",
        "muted"));
    }
    el.appendChild(htmlEl("h3", "Applicable layers"));
    if (!applicable.length) {
      el.appendChild(htmlEl("p", V.ignoredLowSupportNote(summary, defaults)
        ? "No applicable layers. " + V.noSignificantChangesText(summary, defaults)
        : "No applicable layers. The base and target profiles have the same observed structure."));
    } else {
      const p = htmlEl("p");
      applicable.forEach(function (layer) {
        const b = badge(layer);
        b.className = "badge " + (layer === state.layer ? "changed" : "context");
        p.appendChild(b);
      });
      el.appendChild(p);
      el.appendChild(htmlEl("p",
        "Current layer: " + part.counts.materialNodeCount + " delta node(s)" +
        (part.counts.contextNodeCount ? ", " + part.counts.contextNodeCount + " context node(s)" : "") + ", " +
        part.counts.residualCount + " residual node(s), " +
        part.counts.materialEdgeCount + " edge(s)" +
        (part.topFiltered ? " (top-N filter active)" : "") + "."));
    }

    const meta = document.createElement("details");
    meta.id = "overview-metadata";
    meta.className = "metadata-disclosure";
    meta.appendChild(htmlEl("summary", "Provenance & metadata"));
    const version = document.body.getAttribute("data-version") || "";
    if (version) addKv(meta, "Version", "v" + version);
    const inputs = model.inputs || {};
    addKv(meta, "Base profile", inputs.base_profile || "");
    addKv(meta, "Target profile", inputs.target_profile || "");
    if (inputs.base_format) addKv(meta, "Base format", inputs.base_format);
    if (inputs.target_format) addKv(meta, "Target format", inputs.target_format);
    addKv(meta, "Base ctags", inputs.base_ctags || "");
    addKv(meta, "Target ctags", inputs.target_ctags || "");
    if (inputs.base_ctags_used !== undefined && inputs.base_ctags_used !== null) {
      addKv(meta, "Base ctags used", inputs.base_ctags_used ? "yes" : "no");
    }
    if (inputs.target_ctags_used !== undefined && inputs.target_ctags_used !== null) {
      addKv(meta, "Target ctags used", inputs.target_ctags_used ? "yes" : "no");
    }
    if (inputs.base_capture) addKv(meta, "Base capture", inputs.base_capture);
    if (inputs.target_capture) addKv(meta, "Target capture", inputs.target_capture);
    if (inputs.base_coverage) addKv(meta, "Base coverage", inputs.base_coverage);
    if (inputs.target_coverage) addKv(meta, "Target coverage", inputs.target_coverage);
    meta.appendChild(overviewLegend());
    meta.appendChild(htmlEl("h3", "Provenance & caveats"));
    meta.appendChild(htmlEl("p", provenanceCaveat(), "muted"));
    meta.appendChild(htmlEl("p", "Share is the percent of total " + unit + " on one side. pp means percentage points, the difference in share between base and target. Materiality is the minimum share a node or edge delta needs. A residual groups the deltas below that threshold. Edge labels show weight with its unit; edge coverage is derived separately from endpoint line coverage.", "muted"));
    meta.appendChild(htmlEl("p", "Select a node or edge to inspect full identity, hierarchy path, source location, weight and share, sampling interval, coverage, and risk. Double-click a node, press Shift+Enter on it, or use Drill down to descend to the next applicable layer.", "muted"));
    el.appendChild(meta);
    return;
  }

  const residual = part.residualNodes.find(function (r) { return r.id === state.selected; });
  if (residual) {
    renderResidualDetails(el, residual);
    return;
  }

  const node = part.nodes.find(function (n) { return n.id === state.selected; });
  if (!node) {
    el.appendChild(htmlEl("p", "Selected node is not present at this layer/focus.", "muted"));
    return;
  }
  const h = htmlEl("h2");
  h.appendChild(htmlEl("code", nodeDisplayName(node)));
  h.appendChild(badge(node.change));
  el.appendChild(h);
  if (node.is_context) {
    el.appendChild(htmlEl("p", "Context endpoint added for an edge delta (not itself a node delta at this layer).", "muted"));
  }
  renderMetricRows(el, V.nodeMetricRows(node, layerCtx(), model));

  const stdlibMembers = (node.stdlib && node.stdlib.members) || [];
  if (stdlibMembers.length) {
    el.appendChild(htmlEl("h3", "Collapsed std symbols (" + stdlibMembers.length + ")"));
    const ul = htmlEl("ul");
    const c = modelCtx();
    const unit = V.weightUnit(model.inputs);
    for (const member of stdlibMembers.slice(0, 25)) {
      const li = htmlEl("li");
      li.appendChild(htmlEl("code", member.qualified_name));
      const loc = member.file ? ": " + member.file + (member.line ? ":" + member.line : "") : "";
      li.appendChild(htmlEl("span", loc + " · " + V.weightSummary(c, member.weight_base, member.weight_target, unit), "muted"));
      ul.appendChild(li);
    }
    el.appendChild(ul);
    if (stdlibMembers.length > 25) {
      el.appendChild(htmlEl("p", (stdlibMembers.length - 25) + " more", "muted"));
    }
  }

  const descendants = (node.descendants || []).filter(function (desc) {
    if (state.hideTests && desc.is_test) return false;
    return V.nodeKindEnabled(desc, state);
  });
  if (descendants.length) {
    el.appendChild(htmlEl("h3", "Descendant symbol deltas (" + descendants.length + ")"));
    const ul = htmlEl("ul");
    const c = modelCtx();
    const unit = V.weightUnit(model.inputs);
    const sorted = descendants.slice().sort(function (a, b) {
      const da = Math.abs(V.shareDeltaPct(c, a.weight_base, a.weight_target));
      const db = Math.abs(V.shareDeltaPct(c, b.weight_base, b.weight_target));
      return db - da || (a.id < b.id ? -1 : 1);
    });
    for (const desc of sorted) {
      const li = htmlEl("li");
      li.appendChild(htmlEl("code", desc.qualified_name || desc.name || desc.id));
      li.appendChild(badge(desc.change));
      const loc = desc.file ? ": " + desc.file + (desc.line ? ":" + desc.line : "") : "";
      li.appendChild(htmlEl("span", loc + " · " + V.weightSummary(c, desc.weight_base, desc.weight_target, unit), "muted"));
      ul.appendChild(li);
    }
    el.appendChild(ul);
  }

  const rawTouching = incidentRawEdges(currentLayer(), state.selected);
  const materialEdgeKeys = new Set(part.materialEdges.map(edgeKey));
  const promotedEdgeKeys = state.promotedEdges;
  if (rawTouching.length) {
    el.appendChild(htmlEl("h3", "Incident edge deltas (" + rawTouching.length + ")"));
    const ul = htmlEl("ul");
    for (const item of rawTouching) {
      const e = item.edge;
      const key = edgeKey(e);
      const isMaterial = materialEdgeKeys.has(key);
      const isPromoted = promotedEdgeKeys.has(key);
      const li = htmlEl("li");
      const btn = htmlEl("button", null, "edge-link " + (item.added ? "edge-added" : "edge-removed"));
      btn.type = "button";
      btn.title = isMaterial || isPromoted ? "Focus this edge delta" : "Promote this suppressed edge delta";
      btn.appendChild(document.createTextNode((item.added ? "+ " : "− ") + e.from + " → " + e.to));
      const share = item.added
        ? V.shareText(modelCtx(), e.weight_target, "target")
        : V.shareText(modelCtx(), e.weight_base, "base");
      btn.appendChild(htmlEl("span", " · " + V.edgeWeightLabel(e, model.inputs) + " (" + share + ")", "muted"));
      if (!isMaterial && !isPromoted) {
        btn.appendChild(document.createTextNode(" "));
        btn.appendChild(htmlEl("span", "Suppressed", "badge suppressed"));
      }
      if (e.coverage) {
        const endpoints = V.edgeEndpointCoverage(e, currentLayer().nodes);
        btn.appendChild(document.createTextNode(" "));
        btn.appendChild(htmlEl("span", "Coverage: " + V.edgeCoverageText(e, endpoints.from, endpoints.to), "muted"));
      }
      btn.addEventListener("click", function () {
        selectActiveEdge(Object.assign({}, e, { added: item.added }));
      });
      li.appendChild(btn);
      ul.appendChild(li);
    }
    el.appendChild(ul);
  }

  const next = nextApplicableLayer();
  if (next) {
    const btn = htmlEl("button", "Drill down to " + next + " →");
    btn.addEventListener("click", function () { drillDown(state.selected); });
    const p = htmlEl("p");
    p.appendChild(btn);
    el.appendChild(p);
  }
}

function syncPanelToggles() {
  document.body.classList.toggle("review-collapsed", !!state.reviewCollapsed);
  const files = document.getElementById("files");
  const brief = document.getElementById("brief");
  const triage = document.getElementById("triage");
  const filesBtn = document.getElementById("btn-toggle-files");
  const briefBtn = document.getElementById("btn-toggle-brief");
  const triageBtn = document.getElementById("btn-toggle-triage");
  if (files) files.classList.toggle("collapsed", state.filesCollapsed);
  if (brief) brief.classList.toggle("collapsed", state.briefCollapsed);
  if (triage) triage.classList.toggle("collapsed", state.triageCollapsed);
  if (filesBtn) {
    filesBtn.textContent = state.filesCollapsed ? "▸" : "▾";
    filesBtn.setAttribute("aria-expanded", String(!state.filesCollapsed));
    filesBtn.title = state.filesCollapsed ? "Expand files worth opening" : "Collapse files worth opening";
    filesBtn.setAttribute("aria-label", state.filesCollapsed ? "Expand files worth opening" : "Collapse files worth opening");
  }
  if (briefBtn) {
    briefBtn.textContent = state.briefCollapsed ? "▸" : "▾";
    briefBtn.setAttribute("aria-expanded", String(!state.briefCollapsed));
    briefBtn.title = state.briefCollapsed ? "Expand 30-second PR brief" : "Collapse 30-second PR brief";
    briefBtn.setAttribute("aria-label", state.briefCollapsed ? "Expand 30-second PR brief" : "Collapse 30-second PR brief");
  }
  if (triageBtn) {
    triageBtn.textContent = state.triageCollapsed ? "▸" : "▾";
    triageBtn.setAttribute("aria-expanded", String(!state.triageCollapsed));
    triageBtn.title = state.triageCollapsed ? "Expand triage" : "Collapse triage";
    triageBtn.setAttribute("aria-label", state.triageCollapsed ? "Expand triage" : "Collapse triage");
  }
  const reviewBtn = document.getElementById("btn-toggle-review");
  if (reviewBtn) {
    reviewBtn.setAttribute("aria-expanded", String(!state.reviewCollapsed));
    reviewBtn.classList.toggle("active", !state.reviewCollapsed);
    reviewBtn.title = state.reviewCollapsed ? "Show review rail" : "Hide review rail";
    reviewBtn.setAttribute("aria-label", state.reviewCollapsed ? "Show review rail" : "Hide review rail");
  }
}

function syncDetailsToggle() {
  const btn = document.getElementById("btn-toggle-details");
  document.body.classList.toggle("details-collapsed", !!state.detailsCollapsed);
  if (btn) {
    btn.setAttribute("aria-expanded", String(!state.detailsCollapsed));
    btn.classList.toggle("active", !state.detailsCollapsed);
    btn.title = state.detailsCollapsed ? "Show details panel" : "Hide details panel";
    btn.setAttribute("aria-label", state.detailsCollapsed ? "Show details panel" : "Hide details panel");
  }
}

function syncControls() {
  const chkHide = document.getElementById("chk-hide-tests");
  const chkMat = document.getElementById("chk-material");
  const chkCov = document.getElementById("chk-uncovered");
  const covFilter = document.getElementById("coverage-filter");
  const minShare = document.getElementById("min-share");
  const topN = document.getElementById("top-n");
  const minEdge = document.getElementById("min-edge");
  if (chkHide) chkHide.checked = state.hideTests;
  if (chkMat) chkMat.checked = state.materialOnly;
  if (covFilter) covFilter.hidden = !hasCoverage();
  if (chkCov) {
    chkCov.checked = state.coverageOnly && hasCoverage();
    chkCov.disabled = !hasCoverage();
  }
  if (minShare) {
    minShare.value = String(state.materialityPct);
    minShare.disabled = !state.materialOnly;
  }
  if (topN) topN.value = String(state.topN);
  if (minEdge) minEdge.value = String(state.minEdgeWeight);
  const kindControls = [
    ["chk-node-added", "nodeKinds", "added"],
    ["chk-node-changed", "nodeKinds", "changed"],
    ["chk-node-removed", "nodeKinds", "removed"],
    ["chk-edge-added", "edgeKinds", "added"],
    ["chk-edge-removed", "edgeKinds", "removed"]
  ];
  for (const item of kindControls) {
    const input = document.getElementById(item[0]);
    if (!input) continue;
    const map = state[item[1]] || {};
    input.checked = map[item[2]] !== false;
  }
  const summaryEl = document.getElementById("filters-summary");
  if (summaryEl) {
    const active = state.materialOnly && state.materialityPct > 0;
    summaryEl.textContent = "Filters · materiality " + (active ? "≥" + state.materialityPct + "%" : "off");
  }
  syncPanelToggles();
  syncDetailsToggle();
}

function populateFindOptions() {
  const list = document.getElementById("find-options");
  clear(list);
  const symbols = V.filteredSymbolNodes(symbolLayer(), state).slice()
    .sort(function (a, b) { return V.compareNodes(modelCtx(), a, b); });
  const seen = new Set();
  for (const n of symbols) {
    if (seen.has(n.id)) continue;
    seen.add(n.id);
    const opt = document.createElement("option");
    opt.value = n.id;
    const display = n.qualified_name || n.label || n.id;
    opt.label = display + (n.file ? " · " + n.file : "");
    list.appendChild(opt);
  }
}

function jumpToFind(query) {
  const q = String(query || "").trim().toLowerCase();
  if (!q) return;
  const symbols = V.filteredSymbolNodes(symbolLayer(), state);
  let match = symbols.find(function (n) { return String(n.id).toLowerCase() === q; });
  if (!match) {
    match = symbols.find(function (n) {
      return String(n.qualified_name || n.label || "").toLowerCase() === q;
    });
  }
  if (!match) {
    const matches = symbols.filter(function (n) {
      return [n.id, n.qualified_name, n.label, n.file].some(function (v) {
        return v && String(v).toLowerCase().includes(q);
      });
    });
    matches.sort(function (a, b) { return V.compareNodes(modelCtx(), a, b); });
    match = matches[0];
  }
  if (match) selectSymbolNode(match.id);
}

function clearHiddenSelection() {
  if (!state.selected && !state.selectedEdge) return;
  const part = currentPartition();
  const nodeVisible = state.selected && part.nodes.some(function (n) { return n.id === state.selected; });
  const edgeVisible = !state.selectedEdge || part.edges.some(function (e) { return edgeKey(e) === state.selectedEdge; });
  if (!nodeVisible || !edgeVisible) {
    state.selected = null;
    state.selectedEdge = null;
  }
}

let activeCardKey = null;

function hideIdentityCard() {
  const card = document.getElementById("identity-card");
  if (!card) return false;
  const wasVisible = !card.hidden;
  card.hidden = true;
  clear(card);
  activeCardKey = null;
  return wasVisible;
}

function showIdentityCard(key, titleText, rows, anchor) {
  const card = document.getElementById("identity-card");
  if (!card) return;
  if (activeCardKey !== key) {
    clear(card);
    card.appendChild(htmlEl("div", titleText, "card-title"));
    for (const row of rows || []) {
      const p = htmlEl("div", null, "card-row");
      p.appendChild(htmlEl("strong", row.label + ": "));
      if (row.label === "Suppression") p.appendChild(htmlEl("span", row.value, "badge suppressed"));
      else p.appendChild(htmlEl("span", row.value));
      card.appendChild(p);
    }
    activeCardKey = key;
  }
  card.hidden = false;
  const pane = paneSize();
  const pos = V.placeCard(pane.w, pane.h, anchor, card.offsetWidth, card.offsetHeight, 8);
  card.style.left = pos.x + "px";
  card.style.top = pos.y + "px";
}
