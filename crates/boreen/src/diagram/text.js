"use strict";
const C4 = (globalThis.C4View = globalThis.C4View || {});

C4.truncateMiddle = function (text, max) {
  const s = String(text === undefined || text === null ? "" : text);
  const limit = Math.max(0, Math.floor(Number(max) || 0));
  if (limit === 0) return "";
  if (s.length <= limit) return s;
  if (limit === 1) return "…";
  const remain = limit - 1;
  const left = Math.ceil(remain / 2);
  const right = Math.floor(remain / 2);
  return s.slice(0, left) + "…" + (right > 0 ? s.slice(s.length - right) : "");
};

C4.fitLabel = function (text, width, options) {
  const opts = options || {};
  const fontSize = Number(opts.fontSize) || 11;
  const factor = opts.factor === undefined ? 0.6 : Number(opts.factor);
  const padding = opts.padding === undefined ? 0 : Number(opts.padding);
  const charWidth = fontSize * factor;
  const usable = Number(width) - padding;
  const maxChars = charWidth > 0 && usable > 0
    ? Math.max(1, Math.floor(usable / charWidth + 1e-9))
    : 1;
  const s = String(text === undefined || text === null ? "" : text);
  if (s.length <= maxChars) return s;
  const sepIndex = s.lastIndexOf("::");
  if (sepIndex > 0) {
    const suffix = s.slice(sepIndex);
    if (suffix.length <= Math.floor(maxChars * 0.6)) {
      const headBudget = maxChars - suffix.length;
      const head = s.slice(0, sepIndex);
      if (headBudget > 0) {
        return C4.truncateMiddle(head, headBudget) + suffix;
      }
    }
  }
  return C4.truncateMiddle(s, maxChars);
};

C4.placeCard = function (paneW, paneH, anchor, cardW, cardH, margin) {
  const m = margin === undefined ? 8 : Math.max(0, Number(margin) || 0);
  const pw = Math.max(0, Number(paneW) || 0);
  const ph = Math.max(0, Number(paneH) || 0);
  const cw = Math.max(0, Number(cardW) || 0);
  const ch = Math.max(0, Number(cardH) || 0);
  const ax = Number(anchor && anchor.x) || 0;
  const ay = Number(anchor && anchor.y) || 0;
  const aw = anchor && anchor.w !== undefined ? Math.max(0, Number(anchor.w) || 0) : 0;
  const ah = anchor && anchor.h !== undefined ? Math.max(0, Number(anchor.h) || 0) : 0;
  const gap = 8;
  let x = ax + aw + gap;
  let y = ay + ah + gap;
  if (x + cw > pw - m) x = ax - cw - gap;
  if (y + ch > ph - m) y = ay - ch - gap;
  const maxX = Math.max(m, pw - m - cw);
  const maxY = Math.max(m, ph - m - ch);
  return {
    x: Math.max(m, Math.min(x, maxX)),
    y: Math.max(m, Math.min(y, maxY))
  };
};

C4.sourceLocation = function (node) {
  if (!node || !node.file) return "";
  return node.file + (node.line ? ":" + node.line : "");
};

C4.nodeSubline = function (node, layer) {
  if (!node) return "";
  if (node.kind === "residual") return node.sublabel || "";
  const desc = node.descendants || [];
  if (layer === "symbol" || (!desc.length && node.file)) {
    return C4.sourceLocation(node);
  }
  let added = 0, removed = 0, changed = 0;
  for (const d of desc) {
    if (d.change === "added") added++;
    else if (d.change === "removed") removed++;
    else if (d.change === "changed") changed++;
  }
  if (added || removed || changed) return "+" + added + " -" + removed + " ~" + changed + " symbols";
  return "";
};

if (typeof module !== "undefined" && module.exports) module.exports = C4;
