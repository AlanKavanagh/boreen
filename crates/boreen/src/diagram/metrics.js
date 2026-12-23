"use strict";
const C4 = (globalThis.C4View = globalThis.C4View || {});

const COUNT_WEIGHT_FORMATS = {
  folded: true,
  cpuprofile: true,
  "jfr-json": true
};

C4.countWeightsAvailable = function (inputs) {
  const i = inputs || {};
  for (const format of [i.base_format, i.target_format]) {
    if (format === undefined || format === null || format === "") continue;
    if (!COUNT_WEIGHT_FORMATS[String(format)]) return false;
  }
  return true;
};

C4.weightUnit = function (inputs) {
  return C4.countWeightsAvailable(inputs) ? "samples" : "weight";
};

C4.edgeIsRemoved = function (edge) {
  if (!edge) return false;
  if (edge.added === false) return true;
  return edge.change === "removed";
};

C4.edgeWeightValue = function (edge) {
  if (!edge) return 0;
  return C4.edgeIsRemoved(edge)
    ? Number(edge.weight_base) || 0
    : Number(edge.weight_target) || 0;
};

C4.edgeWeightLabel = function (edge, inputs) {
  return C4.fmtInt(C4.edgeWeightValue(edge)) + " " + C4.weightUnit(inputs);
};

C4.coveragePercent = function (cov) {
  if (!cov || !(Number(cov.total_lines) > 0)) return "?";
  return Math.round((Number(cov.covered_lines) || 0) * 100 / Number(cov.total_lines)) + "%";
};

C4.coverageDetail = function (cov) {
  if (!cov) return "unknown";
  const status = cov.status || "unknown";
  if (!(Number(cov.total_lines) > 0)) return status + " · no matching line coverage";
  return status + " · " + C4.fmtInt(cov.covered_lines || 0) + "/" + C4.fmtInt(cov.total_lines || 0) +
    " lines (" + C4.coveragePercent(cov) + ")";
};

C4.coverageTotalsText = function (label, totals) {
  if (!totals) return "";
  const covered = Number(totals.covered_lines) || 0;
  const total = Number(totals.total_lines) || 0;
  const pct = total > 0 ? " (" + Math.round(covered * 100 / total) + "%)" : "";
  let text = (label ? label + " " : "") + C4.fmtInt(covered) + "/" + C4.fmtInt(total) + " lines" + pct;
  if (Number(totals.unmatched_files) > 0) text += ", " + C4.fmtInt(totals.unmatched_files) + " unmatched file(s)";
  return text;
};

C4.edgeCoverageGlyph = function (status) {
  if (status === "covered") return "✓";
  if (status === "partial") return "◐";
  if (status === "uncovered") return "✗";
  return "?";
};

C4.edgeCoverageMarker = function (status) {
  return "cov " + C4.edgeCoverageGlyph(status);
};

function endpointCoverageText(status, cov) {
  const resolvedStatus = (cov && cov.status) || status || "unknown";
  if (cov && Number(cov.total_lines) > 0) {
    return resolvedStatus + " (" + C4.fmtInt(cov.covered_lines || 0) + "/" + C4.fmtInt(cov.total_lines || 0) + " lines)";
  }
  if (resolvedStatus === "unknown") return "unknown (no matching line coverage)";
  return resolvedStatus + " (line counts unavailable)";
}

C4.edgeCoverageText = function (edge, fromCov, toCov) {
  const cov = edge && edge.coverage;
  if (!cov) return "derived from endpoints · endpoint coverage unknown";
  const status = cov.status || "unknown";
  const fromStatus = cov.from_status || "unknown";
  const toStatus = cov.to_status || "unknown";
  return "derived from endpoints · from " + endpointCoverageText(fromStatus, fromCov) +
    ", to " + endpointCoverageText(toStatus, toCov) + " · edge status " + status;
};

C4.modelHasCoverage = function (model) {
  if (!model) return false;
  if (model.summary && model.summary.coverage) return true;
  const inputs = model.inputs || {};
  return !!(inputs.base_coverage || inputs.target_coverage);
};

function nodeLookup(layerNodes) {
  if (!layerNodes) return new Map();
  if (layerNodes instanceof Map) return layerNodes;
  return new Map(layerNodes.map(function (n) { return [n.id, n]; }));
}

function endpointNodeCoverage(node, removed) {
  if (!node) return null;
  if (removed) return node.coverage_base || node.coverage_target || null;
  return node.coverage_target || node.coverage_base || null;
}

C4.edgeEndpointCoverage = function (edge, layerNodes) {
  const map = nodeLookup(layerNodes);
  const removed = C4.edgeIsRemoved(edge);
  const fromNode = map.get(edge && edge.from);
  const toNode = map.get(edge && edge.to);
  return {
    from: endpointNodeCoverage(fromNode, removed),
    to: endpointNodeCoverage(toNode, removed)
  };
};

function c4Path(entity) {
  if (!entity) return "";
  return [entity.system, entity.container, entity.component].filter(Boolean).join(" / ");
}

function nodeCoverageValue(node, model) {
  if (node.coverage_base && node.coverage_target) {
    return "base " + C4.coverageDetail(node.coverage_base) +
      " · target " + C4.coverageDetail(node.coverage_target);
  }
  const cov = node.coverage_target || node.coverage_base;
  if (cov) return C4.coverageDetail(cov);
  if (C4.modelHasCoverage(model)) return "unknown (no matching coverage data for this node)";
  return null;
}

C4.nodeMetricRows = function (node, ctx, model) {
  const rows = [];
  if (!node) return rows;
  const layer = (ctx && ctx.layer) || "symbol";
  const inputs = (model && model.inputs) || {};
  const unit = C4.weightUnit(inputs);
  const push = function (label, value) {
    if (value === undefined || value === null || value === "") return;
    rows.push({ label: label, value: String(value) });
  };

  if (node.kind === "residual") {
    push("Identity", node.label || node.id);
    push("Type", "residual");
    push("Group", node.groupId);
    push("Hierarchy path", c4Path(node));
    push("Suppressed node deltas", C4.fmtInt(node.suppressedNodeCount || 0));
    push("Suppressed edge deltas", C4.fmtInt(node.suppressedEdgeCount || 0));
    if (Number.isFinite(Number(node.summedSharePct))) {
      push("Summed share", Number(node.summedSharePct).toFixed(2) + "% (node " +
        Number(node.nodeSharePct || 0).toFixed(2) + "%, edge " +
        Number(node.edgeSharePct || 0).toFixed(2) + "%)");
    }
    push("Change mix", "+" + (node.added || 0) + " −" + (node.removed || 0) + " ~" +
      (node.changed || 0) + " nodes · +" + (node.edgesAdded || 0) + " −" +
      (node.edgesRemoved || 0) + " edges");
    return rows;
  }

  const identity = node.qualified_name || node.label || node.id;
  push("Identity", identity);
  if (node.id && node.id !== identity) push("ID", node.id);

  if (node.stdlib) {
    push("Status", node.change + (node.is_test ? " · test/bench" : ""));
    push("Hierarchy path", c4Path(node));
    push("Stdlib", node.stdlib.label || node.stdlib.key || "");
    const memberCount = (node.stdlib.members || []).length;
    if (memberCount > 0) push("Collapsed std symbols", C4.fmtInt(memberCount));
    push("Weight and share", C4.weightSummary(ctx, node.weight_base, node.weight_target, unit));
    push("Sampling interval", C4.samplingText("node", layer, model, node));
    return rows;
  }

  if (node.is_context || node.change === "context") {
    push("Status", "context");
    push("Hierarchy path", c4Path(node));
    push("Source", C4.sourceLocation(node));
    return rows;
  }

  push("Status", node.change + (node.is_test ? " · test/bench" : ""));
  push("Hierarchy path", c4Path(node));
  push("Kind", node.kind || "");
  push("Signature", node.signature || "");
  push("Source", C4.sourceLocation(node));
  push("Weight and share", C4.weightSummary(ctx, node.weight_base, node.weight_target, unit));
  push("Sampling interval", C4.samplingText("node", layer, model, node));
  const covValue = nodeCoverageValue(node, model);
  if (covValue !== null) push("Coverage", covValue);
  const risk = C4.riskForNode(node);
  if (risk) push("Risk", C4.riskDetailText(risk));
  return rows;
};

C4.edgeMetricRows = function (edge, ctx, model, layerNodes) {
  const rows = [];
  if (!edge) return rows;
  const layer = (ctx && ctx.layer) || "symbol";
  const inputs = (model && model.inputs) || {};
  const unit = C4.weightUnit(inputs);
  const removed = C4.edgeIsRemoved(edge);
  const map = nodeLookup(layerNodes);
  const fromNode = map.get(edge.from);
  const toNode = map.get(edge.to);
  const push = function (label, value) {
    if (value === undefined || value === null || value === "") return;
    rows.push({ label: label, value: String(value) });
  };

  push("Status", edge.change || (removed ? "removed" : "added"));
  const fromIdentity = fromNode ? (fromNode.qualified_name || fromNode.label || fromNode.id) : edge.from;
  const toIdentity = toNode ? (toNode.qualified_name || toNode.label || toNode.id) : edge.to;
  push("From", fromIdentity);
  if (fromIdentity !== edge.from) push("From ID", edge.from);
  push("From hierarchy path", c4Path(fromNode));
  push("From source", C4.sourceLocation(fromNode));
  push("To", toIdentity);
  if (toIdentity !== edge.to) push("To ID", edge.to);
  push("To hierarchy path", c4Path(toNode));
  push("To source", C4.sourceLocation(toNode));
  push("Weight and share", C4.edgeWeightLabel(edge, inputs) + " · " +
    C4.weightSummary(ctx, edge.weight_base, edge.weight_target, unit));
  push("Sampling interval", C4.samplingText("edge", layer, model, edge));
  if (C4.modelHasCoverage(model) || edge.coverage) {
    const endpoints = C4.edgeEndpointCoverage(edge, map);
    push("Coverage", C4.edgeCoverageText(edge, endpoints.from, endpoints.to));
  }
  if (edge.suppressed) push("Suppression", "Suppressed");
  return rows;
};

C4.metricRowsText = function (rows) {
  return (rows || []).map(function (row) { return row.label + ": " + row.value; }).join(" · ");
};

if (typeof module !== "undefined" && module.exports) module.exports = C4;
