"use strict";
const C4 = (globalThis.C4View = globalThis.C4View || {});

const MIN_K = 0.001;
const MAX_K = 4;

C4.fitView = function (paneW, paneH, layoutW, layoutH, margin) {
  const m = margin === undefined ? 24 : margin;
  const pw = Math.max(1, Number(paneW) || 0);
  const ph = Math.max(1, Number(paneH) || 0);
  const lw = Math.max(1, Number(layoutW) || 0);
  const lh = Math.max(1, Number(layoutH) || 0);
  const availW = Math.max(1, pw - 2 * m);
  const availH = Math.max(1, ph - 2 * m);
  const k = Math.max(MIN_K, Math.min(1, availW / lw, availH / lh));
  return {
    x: (pw - lw * k) / 2,
    y: (ph - lh * k) / 2,
    k: k
  };
};

C4.autoView = function (paneW, paneH, layoutW, layoutH, margin) {
  const fit = C4.fitView(paneW, paneH, layoutW, layoutH, margin);
  if (fit.k >= 0.7) return fit;
  return { x: 0, y: 0, k: 1 };
};

C4.zoomAt = function (view, factor, cx, cy, minK, maxK) {
  const lo = minK === undefined ? MIN_K : minK;
  const hi = maxK === undefined ? MAX_K : maxK;
  const oldK = Math.max(MIN_K, Number(view.k) || MIN_K);
  const newK = Math.max(lo, Math.min(hi, oldK * factor));
  const contentX = (cx - view.x) / oldK;
  const contentY = (cy - view.y) / oldK;
  return {
    x: cx - contentX * newK,
    y: cy - contentY * newK,
    k: newK
  };
};

C4.zoomToTarget = function (paneW, paneH, box, k) {
  const pw = Math.max(1, Number(paneW) || 0);
  const ph = Math.max(1, Number(paneH) || 0);
  const targetK = Math.max(MIN_K, Math.min(MAX_K, k === undefined ? 1.45 : Number(k) || 1.45));
  const cx = box.x + box.w / 2;
  const cy = box.y + box.h / 2;
  return {
    x: pw / 2 - cx * targetK,
    y: ph / 2 - cy * targetK,
    k: targetK
  };
};

C4.mapPointer = function (rect, clientX, clientY) {
  return { x: clientX - rect.left, y: clientY - rect.top };
};

if (typeof module !== "undefined" && module.exports) module.exports = C4;
