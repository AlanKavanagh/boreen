"use strict";
const C4View = (globalThis.C4View = globalThis.C4View || {});

C4View.fmtInt = function (value) {
  const n = Math.round(Number(value) || 0);
  return String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
};

C4View.signedInt = function (value) {
  const n = Math.round(Number(value) || 0);
  return (n > 0 ? "+" : n < 0 ? "−" : "±") + C4View.fmtInt(Math.abs(n));
};

C4View.signedPp = function (value) {
  const n = Number(value) || 0;
  return (n > 0 ? "+" : n < 0 ? "−" : "±") + Math.abs(n).toFixed(2);
};

C4View.truncate = function (text, max) {
  const s = String(text === undefined || text === null ? "" : text);
  return s.length > max ? s.slice(0, Math.max(1, max - 1)) + "…" : s;
};

C4View.shareBase = function (ctx, weight) {
  const t = Number(ctx.baseSamples) || 0;
  return t > 0 ? (Number(weight) || 0) / t : 0;
};

C4View.shareTarget = function (ctx, weight) {
  const t = Number(ctx.targetSamples) || 0;
  return t > 0 ? (Number(weight) || 0) / t : 0;
};

C4View.shareDeltaPct = function (ctx, baseW, targetW) {
  return (C4View.shareTarget(ctx, targetW) - C4View.shareBase(ctx, baseW)) * 100;
};

C4View.maxSharePct = function (ctx, baseW, targetW) {
  return Math.max(C4View.shareBase(ctx, baseW), C4View.shareTarget(ctx, targetW)) * 100;
};

C4View.edgeSharePct = function (ctx, edge) {
  return C4View.maxSharePct(ctx, edge.weight_base, edge.weight_target);
};

C4View.shareText = function (ctx, weight, side) {
  const frac = side === "base" ? C4View.shareBase(ctx, weight) : C4View.shareTarget(ctx, weight);
  return (frac * 100).toFixed(2) + "%";
};

C4View.shareMoveText = function (ctx, baseW, targetW) {
  const b = C4View.shareBase(ctx, baseW) * 100;
  const t = C4View.shareTarget(ctx, targetW) * 100;
  return b.toFixed(2) + "% → " + t.toFixed(2) + "% (" + C4View.signedPp(t - b) + " pp)";
};

C4View.weightSummary = function (ctx, baseW, targetW, unit) {
  const weightUnit = unit || "samples";
  return "base " + C4View.fmtInt(baseW) + " (" + C4View.shareText(ctx, baseW, "base") + ") → target " +
    C4View.fmtInt(targetW) + " (" + C4View.shareText(ctx, targetW, "target") + ") · Δ " +
    C4View.signedInt((Number(targetW) || 0) - (Number(baseW) || 0)) + " " + weightUnit + " (" +
    C4View.signedPp(C4View.shareDeltaPct(ctx, baseW, targetW)) + " pp)";
};

C4View.parseParts = function (id) {
  const parts = String(id).split(":");
  return {
    system: parts[0] || "root",
    container: parts[1] || "default",
    component: parts[2] || ""
  };
};

C4View.parseGroup = function (layer, groupId) {
  const parts = String(groupId).split(":");
  if (layer === "symbol" || layer === "component") {
    return { system: parts[0] || "", container: parts[1] || "", component: "" };
  }
  return { system: parts[0] || "", container: "", component: "" };
};

C4View.groupOf = function (layer, id) {
  const parts = String(id).split(":");
  if (layer === "symbol" || layer === "component") {
    return (parts[0] || "root") + ":" + (parts[1] || "default");
  }
  return parts[0] || "root";
};

C4View.matchesFocus = function (id, focus) {
  if (!focus) return true;
  return id === focus || String(id).startsWith(focus + ":");
};

C4View.nodeFileKey = function (node) {
  return (node && node.file) || "(no ctags file)";
};

C4View.primaryCoverage = function (node) {
  if (!node) return null;
  if (node.change === "removed") return node.coverage_base || null;
  if (node.coverage_target) return node.coverage_target;
  if (node.coverage_base) return node.coverage_base;
  return null;
};

C4View.nodeCoverageStatus = function (node) {
  const cov = C4View.primaryCoverage(node);
  return cov && cov.status ? cov.status : "unknown";
};

C4View.edgeCoverageStatus = function (edge) {
  return edge && edge.coverage && edge.coverage.status ? edge.coverage.status : "unknown";
};

C4View.passesCoverageFilter = function (status, coverageOnly) {
  return !coverageOnly || status === "uncovered" || status === "partial";
};

C4View.riskForNode = function (node) {
  if (!node) return null;
  if (node.stdlib) return null;
  if (node.kind === "residual" || node.is_context || node.change === "context") return null;
  return node.risk || null;
};

C4View.riskScoreText = function (risk) {
  const score = Number(risk && risk.score);
  return Number.isFinite(score) ? score.toFixed(2) : "0.00";
};

C4View.riskLabel = function (node) {
  const risk = C4View.riskForNode(node);
  return risk ? "risk " + C4View.riskScoreText(risk) : null;
};

C4View.riskDetailText = function (risk) {
  if (!risk) return "";
  const production = Number(risk.production_changes) || 0;
  const test = Number(risk.test_changes) || 0;
  const modifier = Number(risk.modifier);
  const modifierText = Number.isFinite(modifier) ? modifier.toFixed(2) : "1.00";
  return C4View.riskScoreText(risk) + " · " + production +
    (production === 1 ? " production change" : " production changes") + ", " +
    test + (test === 1 ? " test change" : " test changes") +
    " · coverage modifier " + modifierText;
};

C4View.edgeKey = function (edge) {
  return edge.from + "\u0000" + edge.to;
};

C4View.nodeSortVolume = function (ctx, node) {
  if (node.kind === "residual") return Number(node.summedSharePct) || 0;
  return Math.abs(C4View.shareDeltaPct(ctx, node.weight_base, node.weight_target));
};

C4View.nodeWeightMove = function (node) {
  if (node.kind === "residual") return Math.abs(Number(node.weight_target) || 0) - (Number(node.weight_base) || 0);
  return Math.abs((Number(node.weight_target) || 0) - (Number(node.weight_base) || 0));
};

C4View.compareNodes = function (ctx, a, b) {
  const va = C4View.nodeSortVolume(ctx, a);
  const vb = C4View.nodeSortVolume(ctx, b);
  if (vb !== va) return vb - va;
  const wa = C4View.nodeWeightMove(a);
  const wb = C4View.nodeWeightMove(b);
  if (wb !== wa) return wb - wa;
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
};

C4View.ignoredDeltaTotal = function (summary) {
  const ignored = summary && summary.ignored;
  if (!ignored) return 0;
  return ["symbol_nodes_added", "symbol_nodes_removed", "symbol_nodes_changed",
    "symbol_edges_added", "symbol_edges_removed"].reduce(function (total, key) {
    return total + (Number(ignored[key]) || 0);
  }, 0);
};

C4View.ignoredLowSupportNote = function (summary, defaults) {
  const total = C4View.ignoredDeltaTotal(summary);
  if (total <= 0) return "";
  const raw = Number(defaults && defaults.materiality_pct);
  const threshold = Number.isFinite(raw) ? raw : 0;
  return total + " low-support symbol delta" + (total === 1 ? "" : "s") +
    " ignored below " + threshold + "% support";
};

C4View.noSignificantChangesText = function (summary, defaults) {
  const note = C4View.ignoredLowSupportNote(summary, defaults);
  if (!note) return "No profile-observed changes.";
  return "No significant profile-observed changes. " + note + ".";
};

if (typeof module !== "undefined" && module.exports) module.exports = C4View;
