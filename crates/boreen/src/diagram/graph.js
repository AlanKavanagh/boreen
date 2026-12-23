let renderedViewRoot = null;

function applyViewTransform() {
  hideIdentityCard();
  if (!renderedViewRoot) return;
  renderedViewRoot.setAttribute(
    "transform",
    "translate(" + state.view.x + "," + state.view.y + ") scale(" + state.view.k + ")"
  );
}

function paneSize() {
  const svg = document.getElementById("graph");
  return {
    w: Math.max(1, Number(svg.clientWidth) || 900),
    h: Math.max(1, Number(svg.clientHeight) || 600)
  };
}

function maxSuppressedShare(data) {
  let max = 0;
  for (const r of (data.residualNodes || [])) {
    for (const item of (r.suppressedNodes || [])) {
      if (Number(item.sharePct) > max) max = Number(item.sharePct);
    }
    for (const item of (r.suppressedEdges || [])) {
      if (Number(item.sharePct) > max) max = Number(item.sharePct);
    }
  }
  return max;
}

function renderEmptyState(data) {
  const emptyText = document.getElementById("empty-state-text");
  const actions = document.getElementById("empty-state-actions");
  clear(actions);
  const ledger = currentLedger(data);
  const reasons = ledger.entries.filter(function (entry) {
    return !entry.informational && entry.count > 0;
  });
  const resetBtn = function () {
    const btn = htmlEl("button", "Reset filters", "empty-action");
    btn.type = "button";
    btn.addEventListener("click", resetFilters);
    actions.appendChild(btn);
  };
  if (reasons.length) {
    const text = reasons.map(function (entry) {
      return V.ledgerEntryText(entry, { omitReveal: true });
    }).join("; ");
    emptyText.textContent = "No changes match the current filters: " + text + ".";
    let hasChangeKind = false;
    for (const entry of reasons) {
      if (entry.reason === "change-kind") {
        hasChangeKind = true;
        continue;
      }
      const btn = ledgerRevealButton(entry, "empty-action");
      if (btn) actions.appendChild(btn);
      if (entry.reason === "materiality") {
        const maxShare = maxSuppressedShare(data);
        if (maxShare > 0 && maxShare < state.materialityPct) {
          const threshold = Math.max(0.01, Math.round(maxShare * 100) / 100);
          const lowerBtn = htmlEl("button", "Lower threshold to " + threshold + "%", "empty-action");
          lowerBtn.type = "button";
          lowerBtn.addEventListener("click", function () { lowerThresholdTo(threshold); });
          actions.appendChild(lowerBtn);
        }
      }
    }
    if (hasChangeKind) {
      const allKindsBtn = htmlEl("button", "Show all changes", "empty-action");
      allKindsBtn.type = "button";
      allKindsBtn.addEventListener("click", showAllChangeKinds);
      actions.appendChild(allKindsBtn);
    }
    resetBtn();
    return;
  }
  if (state.focus) {
    emptyText.textContent = "No changes match focus " + state.focus + ".";
    const clearBtn = htmlEl("button", "Clear focus", "empty-action");
    clearBtn.type = "button";
    clearBtn.addEventListener("click", function () {
      state.focus = "";
      state.selected = null;
      state.selectedEdge = null;
      state.lastLayoutKey = null;
      clearPromotions();
      render();
    });
    actions.appendChild(clearBtn);
    resetBtn();
  } else if (state.hideTests || state.coverageOnly || state.minEdgeWeight > 0 || state.topN > 0 ||
      (state.fileFilter && state.fileFilter.length)) {
    emptyText.textContent = "No changes match the current filters.";
    resetBtn();
  } else {
    emptyText.textContent = "No changes match the current filters/focus.";
  }
}

function nodeCardAnchor(box) {
  return {
    x: state.view.x + box.x * state.view.k,
    y: state.view.y + box.y * state.view.k,
    w: box.w * state.view.k,
    h: box.h * state.view.k
  };
}

function pointCardAnchor(geo) {
  return {
    x: state.view.x + geo.lx * state.view.k,
    y: state.view.y + geo.ly * state.view.k,
    w: 0,
    h: 0
  };
}

function renderGraph() {
  hideIdentityCard();
  const svg = document.getElementById("graph");
  const empty = document.getElementById("empty-state");
  const hasLayers = applicable.length > 0;
  if (!hasLayers) {
    empty.hidden = false;
    svg.style.display = "none";
    const emptyModel = { layer: "symbol", nodes: [], edges_added: [], edges_removed: [] };
    const emptyState = symbolViewState();
    const emptyLedger = ledgerFor(emptyModel, emptyState, V.partitionLayer(emptyModel, emptyState, modelCtx()));
    const low = emptyLedger.entries.find(function (e) { return e.reason === "low-support"; });
    document.getElementById("empty-state-text").textContent = low
      ? V.noSignificantChangesText({}, defaults) + " " + V.ledgerEntryText(low)
      : V.noSignificantChangesText(summary, defaults);
    clear(document.getElementById("empty-state-actions"));
    clear(svg);
    renderedViewRoot = null;
    return;
  }
  const data = currentPartition();
  const hasGraphContent = data.nodes.length > 0 || data.edges.length > 0;
  svg.style.display = "block";
  empty.hidden = hasGraphContent;
  if (!hasGraphContent) renderEmptyState(data);
  clear(svg);
  renderedViewRoot = null;
  if (!hasGraphContent) return;

  const pane = paneSize();
  const layoutKey = state.layer + "\u0000" + state.focus + "\u0000" +
    (state.fileFilter || []).join("\u0000") + "\u0000" +
    data.nodes.map(function (n) { return n.id; }).join("\u0000") + "\u0000" +
    data.edges.length + "\u0000" + data.edges.map(function (e) { return e.from + ">" + e.to; }).join("\u0000");
  const layoutChanged = state.lastLayoutKey !== layoutKey;
  state.lastLayoutKey = layoutKey;
  if (layoutChanged) {
    layout = V.computeLayout({
      layer: state.layer,
      nodes: data.nodes,
      edges: data.edges,
      ctx: modelCtx()
    });
  }

  if (state.zoomTo) {
    const targets = state.zoomTo.map(function (id) { return layout.boxes[id]; }).filter(Boolean);
    state.zoomTo = null;
    if (targets.length) {
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
      for (const box of targets) {
        minX = Math.min(minX, box.x);
        minY = Math.min(minY, box.y);
        maxX = Math.max(maxX, box.x + box.w);
        maxY = Math.max(maxY, box.y + box.h);
      }
      state.view = V.zoomToTarget(pane.w, pane.h, {
        x: minX, y: minY, w: maxX - minX, h: maxY - minY
      }, 1.45);
    }
  } else if (layoutChanged) {
    state.view = V.autoView(pane.w, pane.h, layout.width, layout.height, 24);
  }

  svg.setAttribute("viewBox", "0 0 " + pane.w + " " + pane.h);
  svg.setAttribute("preserveAspectRatio", "none");

  const defs = svgEl("defs");
  const markerAdded = svgEl("marker", { id: "arrow-added", markerWidth: 8, markerHeight: 8, refX: 7, refY: 4, orient: "auto" });
  markerAdded.appendChild(svgEl("path", { d: "M0,0 L8,4 L0,8 z", fill: "#059669" }));
  const markerRemoved = svgEl("marker", { id: "arrow-removed", markerWidth: 8, markerHeight: 8, refX: 7, refY: 4, orient: "auto" });
  markerRemoved.appendChild(svgEl("path", { d: "M0,0 L8,4 L0,8 z", fill: "#dc2626" }));
  defs.appendChild(markerAdded);
  defs.appendChild(markerRemoved);
  svg.appendChild(defs);

  const root = svgEl("g", { transform: "translate(" + state.view.x + "," + state.view.y + ") scale(" + state.view.k + ")" });
  svg.appendChild(root);
  renderedViewRoot = root;

  const c = modelCtx();
  const ctxWithLayer = layerCtx();
  const layerNodes = currentLayer().nodes;
  const labelledEdges = V.selectLabelledEdges(data.edges, state.selectedEdge, c, 10);

  function drawEdges(list, added) {
    for (const e of list) {
      const a = layout.boxes[e.from];
      const b = layout.boxes[e.to];
      if (!a || !b) continue;
      const key = edgeKey(e);
      const focused = state.selectedEdge === key;
      const geo = V.computeEdgeGeometry(a, b);
      const stroke = added ? "#059669" : "#dc2626";
      const edgeView = Object.assign({}, e, {
        added: added,
        change: added ? "added" : "removed",
        suppressed: edgeSuppressed(e)
      });
      const rows = V.edgeMetricRows(edgeView, ctxWithLayer, model, layerNodes);
      const g = svgEl("g", {
        "class": "edge",
        "data-edge-key": key,
        tabindex: 0,
        role: "button",
        "aria-label": V.metricRowsText(rows) + " · press Enter to select"
      });
      const hasCov = hasCoverage() && !!e.coverage;
      const covStatus = V.edgeCoverageStatus(e);
      if (hasCov) g.setAttribute("data-coverage-status", covStatus);
      const hit = svgEl("path", {
        d: geo.d, fill: "none", stroke: "transparent", "stroke-width": 12,
        "pointer-events": "stroke"
      });
      g.appendChild(hit);
      const path = svgEl("path", {
        d: geo.d, fill: "none", stroke: stroke,
        "stroke-width": focused ? 3.6 : 1.8,
        "marker-end": "url(#arrow-" + (added ? "added" : "removed") + ")"
      });
      if (!added) path.setAttribute("stroke-dasharray", "6 4");
      g.appendChild(path);
      const labelled = labelledEdges.has(key);
      if (labelled) {
        const weightText = V.edgeWeightLabel(edgeView, model.inputs);
        const label = svgEl("text", {
          x: geo.lx, y: geo.ly,
          "font-size": focused ? 12 : 11, "font-weight": focused ? 700 : 400,
          "font-family": "sans-serif", fill: added ? "#047857" : "#b91c1c"
        });
        label.textContent = weightText;
        g.appendChild(label);
      }
      if (hasCov) {
        const markerColors = coverageColors(covStatus);
        const marker = svgEl("text", {
          "class": "edge-coverage",
          x: geo.lx,
          y: labelled ? geo.ly + 13 : geo.ly - 4,
          "font-size": 10,
          "font-weight": 600,
          fill: markerColors.text
        });
        marker.textContent = V.edgeCoverageMarker(covStatus);
        g.appendChild(marker);
      }
      const cardTitle = (added ? "Added" : "Removed") + " edge";
      const anchor = function () { return pointCardAnchor(geo); };
      const show = function () { showIdentityCard("edge:" + key, cardTitle, rows, anchor()); };
      g.addEventListener("pointerenter", show);
      g.addEventListener("pointermove", show);
      g.addEventListener("pointerleave", hideIdentityCard);
      g.addEventListener("focus", show);
      g.addEventListener("blur", hideIdentityCard);
      g.addEventListener("click", function (ev) {
        ev.stopPropagation();
        state.selected = e.from;
        state.selectedEdge = key;
        state.detailsCollapsed = false;
        render();
      });
      g.addEventListener("keydown", function (ev) {
        if (ev.key === "Enter" || ev.key === " ") {
          ev.preventDefault();
          ev.stopPropagation();
          state.selected = e.from;
          state.selectedEdge = key;
          state.detailsCollapsed = false;
          render();
        } else if (ev.key === "Escape") {
          ev.preventDefault();
          if (hideIdentityCard()) {
            ev.stopPropagation();
            return;
          }
          clearSelection();
          render();
        }
      });
      root.appendChild(g);
    }
  }
  drawEdges(data.edges.filter(function (e) { return e.added; }), true);
  drawEdges(data.edges.filter(function (e) { return !e.added; }), false);

  const nextLayer = nextApplicableLayer();
  const primaryLabels = readerLabelsForPartition(data);
  for (const n of data.nodes) {
    const box = layout.boxes[n.id];
    if (!box) continue;
    const isResidual = n.kind === "residual";
    const colors = changeColor(n.change);
    const selected = state.selected === n.id;
    const rows = V.nodeMetricRows(n, ctxWithLayer, model);
    const nextHint = nextLayer && !isResidual ? ", Shift+Enter to drill down to " + nextLayer : "";
    const g = svgEl("g", {
      "class": "node",
      role: "button",
      tabindex: 0,
      "aria-label": V.metricRowsText(rows) + " · press Enter to select" + nextHint,
      transform: "translate(" + box.x + "," + box.y + ")"
    });
    const rectAttrs = {
      width: box.w, height: box.h, rx: 8,
      fill: colors.fill, stroke: selected ? "#0f172a" : colors.stroke,
      "stroke-width": selected ? 2.8 : 1.8
    };
    if (isResidual) rectAttrs["stroke-dasharray"] = "6 4";
    g.appendChild(svgEl("rect", rectAttrs));
    const glyph = isResidual ? "" : changeGlyph(n.change);
    const rawPrimary = V.nodePrimaryText(n, primaryLabels, glyph);
    const covReserve = hasCoverage() && !isResidual && !n.stdlib ? 48 : 0;
    const t1 = svgEl("text", {
      x: 10, y: 24, "font-size": 11, "font-weight": 650,
      "class": "node-label", "font-family": "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
      fill: "#0f172a"
    });
    t1.textContent = V.fitLabel(rawPrimary, box.w - 20 - covReserve, { fontSize: 11, factor: 0.6, padding: 0 });
    g.appendChild(t1);
    const subline = V.nodeSubline(n, state.layer);
    const t2 = svgEl("text", {
      x: 10, y: 43, "font-size": 10,
      "class": "node-sub", "font-family": "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
      fill: "#475569"
    });
    t2.textContent = subline
      ? V.fitLabel(subline, box.w - 20, { fontSize: 10, factor: 0.6, padding: 0 })
      : "";
    g.appendChild(t2);
    const riskText = V.riskLabel(n);
    if (riskText) {
      const t3 = svgEl("text", {
        x: 10, y: 57, "font-size": 10, "font-family": "sans-serif", fill: "#475569",
        "class": "node-risk"
      });
      t3.textContent = riskText;
      g.appendChild(t3);
    }
    if (hasCoverage() && !isResidual && !n.stdlib) {
      const nodeCov = V.primaryCoverage(n);
      const status = nodeCov && nodeCov.status ? nodeCov.status : "unknown";
      const covColors = coverageColors(status);
      const pillW = 42, pillH = 17;
      const pill = svgEl("g", {
        "class": "coverage-pill",
        "data-status": status,
        transform: "translate(" + (box.w - pillW - 6) + ",6)"
      });
      pill.appendChild(svgEl("rect", {
        width: pillW, height: pillH, rx: 8,
        fill: covColors.fill, stroke: covColors.stroke, "stroke-width": 1
      }));
      const pillText = svgEl("text", {
        x: pillW / 2, y: 12.2, "text-anchor": "middle",
        "font-size": 10, "font-weight": 700, "font-family": "sans-serif",
        fill: covColors.text
      });
      pillText.textContent = status === "unknown" ? "?" : V.coveragePercent(nodeCov);
      pill.appendChild(pillText);
      g.appendChild(pill);
    }
    const cardTitle = isResidual ? n.label : nodeDisplayName(n);
    const show = function () { showIdentityCard("node:" + n.id, cardTitle, rows, nodeCardAnchor(box)); };
    g.addEventListener("pointerenter", show);
    g.addEventListener("pointermove", show);
    g.addEventListener("pointerleave", hideIdentityCard);
    g.addEventListener("focus", show);
    g.addEventListener("blur", hideIdentityCard);
    g.addEventListener("click", function (ev) {
      ev.stopPropagation();
      state.selected = n.id;
      state.selectedEdge = null;
      state.detailsCollapsed = false;
      render();
    });
    g.addEventListener("dblclick", function (ev) {
      ev.stopPropagation();
      if (isResidual) return;
      drillDown(n.id);
    });
    g.addEventListener("keydown", function (ev) {
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        ev.stopPropagation();
        if (ev.shiftKey && !isResidual) {
          drillDown(n.id);
          return;
        }
        state.selected = n.id;
        state.selectedEdge = null;
        state.detailsCollapsed = false;
        render();
      } else if (ev.key === "Escape") {
        ev.preventDefault();
        if (hideIdentityCard()) {
          ev.stopPropagation();
          return;
        }
        clearSelection();
        render();
      }
    });
    root.appendChild(g);
  }
}
