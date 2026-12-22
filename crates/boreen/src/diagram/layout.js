"use strict";
const C4 = (globalThis.C4View = globalThis.C4View || {});

const COL_W = 340;
const ROW_H = 96;
const NODE_W = 220;
const NODE_H = 64;
const PAD = 44;
const TOP = 68;
const MAX_ROWS = 6;
const GROUP_GAP = 36;

function buildColumnsPacker() {
  const boxes = Object.create(null);
  const colCounts = [];
  let col = 0;
  let row = 0;
  let y = TOP;
  function ensureCol() {
    if (colCounts.length <= col) colCounts.push(0);
  }
  function place(node, gapBefore) {
    ensureCol();
    if (row >= MAX_ROWS) {
      col++;
      row = 0;
      y = TOP;
      ensureCol();
    }
    if (gapBefore && row > 0) y += GROUP_GAP;
    boxes[node.id] = { x: PAD + col * COL_W, y: y, w: NODE_W, h: NODE_H, node: node };
    colCounts[col] = (colCounts[col] || 0) + 1;
    y += ROW_H;
    row++;
  }
  function nextColumn() {
    col++;
    row = 0;
    y = TOP;
    ensureCol();
  }
  return {
    boxes: boxes,
    colCounts: colCounts,
    place: place,
    nextColumn: nextColumn,
    finalize: function () {
      let bottom = TOP;
      for (const id of Object.keys(boxes)) {
        bottom = Math.max(bottom, boxes[id].y + boxes[id].h);
      }
      const width = Math.max(720, PAD * 2 + Math.max(0, colCounts.length - 1) * COL_W + NODE_W);
      const height = Math.max(360, bottom + PAD);
      return {
        boxes: boxes,
        width: width,
        height: height,
        columns: colCounts.slice(),
        maxColumn: colCounts.reduce(function (m, c) { return Math.max(m, c); }, 0)
      };
    }
  };
}

C4.computeLayout = function (input) {
  const layer = input.layer;
  const ctx = input.ctx;
  const nodes = input.nodes || [];
  const edges = input.edges || [];
  const nodeMap = new Map(nodes.map(function (n) { return [n.id, n]; }));
  const nonResidual = nodes.filter(function (n) { return n.kind !== "residual"; });
  const residualNodes = nodes.filter(function (n) { return n.kind === "residual"; });

  const drawnEdges = edges.filter(function (e) {
    return e.from !== e.to && nodeMap.has(e.from) && nodeMap.has(e.to);
  });
  const incoming = new Set();
  for (const e of drawnEdges) {
    if (nodeMap.get(e.to).kind !== "residual" && nodeMap.get(e.from).kind !== "residual") {
      incoming.add(e.to);
    }
  }
  const withIncoming = nonResidual.filter(function (n) { return incoming.has(n.id); }).length;
  const rankMode = nonResidual.length > 0 && withIncoming * 2 >= nonResidual.length;

  const packer = buildColumnsPacker();
  if (rankMode) {
    const ids = new Set(nonResidual.map(function (n) { return n.id; }));
    const outMap = new Map(), inMap = new Map();
    for (const n of nonResidual) {
      outMap.set(n.id, []);
      inMap.set(n.id, []);
    }
    const seen = new Set();
    for (const e of drawnEdges) {
      if (!ids.has(e.from) || !ids.has(e.to)) continue;
      const key = e.from + "\u0000" + e.to;
      if (seen.has(key)) continue;
      seen.add(key);
      outMap.get(e.from).push(e.to);
      inMap.get(e.to).push(e.from);
    }
    const cmp = function (a, b) { return C4.compareNodes(ctx, a, b); };
    let roots = nonResidual.filter(function (n) { return inMap.get(n.id).length === 0; });
    if (!roots.length && nonResidual.length) {
      let minIn = Infinity;
      for (const n of nonResidual) minIn = Math.min(minIn, inMap.get(n.id).length);
      roots = nonResidual.filter(function (n) { return inMap.get(n.id).length === minIn; });
    }
    roots.sort(cmp);

    const color = new Map(), dagOut = new Map(), dagIn = new Map();
    for (const n of nonResidual) {
      dagOut.set(n.id, []);
      dagIn.set(n.id, []);
    }
    function visit(id) {
      color.set(id, 1);
      for (const to of outMap.get(id)) {
        if (color.get(to) === 1) continue;
        dagOut.get(id).push(to);
        dagIn.get(to).push(id);
        if (!color.get(to)) visit(to);
      }
      color.set(id, 2);
    }
    for (const r of roots) if (!color.get(r.id)) visit(r.id);
    for (const n of nonResidual.slice().sort(cmp)) if (!color.get(n.id)) visit(n.id);

    const rank = new Map();
    const indeg = new Map();
    const queue = [];
    for (const n of nonResidual) {
      rank.set(n.id, 0);
      const d = dagIn.get(n.id).length;
      indeg.set(n.id, d);
      if (d === 0) queue.push(n.id);
    }
    let maxRank = 0;
    while (queue.length) {
      const id = queue.shift();
      const r = rank.get(id);
      if (r > maxRank) maxRank = r;
      for (const to of dagOut.get(id)) {
        rank.set(to, Math.max(rank.get(to), r + 1));
        indeg.set(to, indeg.get(to) - 1);
        if (indeg.get(to) === 0) queue.push(to);
      }
    }
    const rankCols = [];
    for (let r = 0; r <= maxRank; r++) rankCols.push([]);
    for (const n of nonResidual) rankCols[rank.get(n.id)].push(n);
    rankCols.forEach(function (colNodes, rankIndex) {
      colNodes.sort(cmp);
      if (rankIndex > 0) packer.nextColumn();
      for (let i = 0; i < colNodes.length; i += MAX_ROWS) {
        if (i > 0) packer.nextColumn();
        const chunk = colNodes.slice(i, i + MAX_ROWS);
        for (const n of chunk) packer.place(n, false);
      }
    });
    placeResidualStrip(packer, residualNodes, ctx);
    const geo = packer.finalize();
    geo.mode = "rank";
    return geo;
  }

  const groups = new Map();
  for (const n of nodes) {
    const key = n.kind === "residual" ? n.groupId : C4.groupOf(layer, n.id);
    let g = groups.get(key);
    if (!g) {
      g = { groupId: key, nodes: [], volume: 0 };
      groups.set(key, g);
    }
    g.nodes.push(n);
    g.volume += C4.nodeSortVolume(ctx, n);
  }
  const orderedGroups = Array.from(groups.values()).sort(function (a, b) {
    if (b.volume !== a.volume) return b.volume - a.volume;
    return a.groupId < b.groupId ? -1 : a.groupId > b.groupId ? 1 : 0;
  });
  for (const g of orderedGroups) {
    g.nodes.sort(function (a, b) { return C4.compareNodes(ctx, a, b); });
    let first = true;
    for (const n of g.nodes) {
      packer.place(n, first);
      first = false;
    }
  }
  const geo = packer.finalize();
  geo.mode = "layer-group";
  return geo;
};

function placeResidualStrip(packer, residualNodes, ctx) {
  if (!residualNodes.length) return;
  const groups = new Map();
  for (const n of residualNodes) {
    let g = groups.get(n.groupId);
    if (!g) {
      g = { groupId: n.groupId, nodes: [] };
      groups.set(n.groupId, g);
    }
    g.nodes.push(n);
  }
  const ordered = Array.from(groups.values()).sort(function (a, b) {
    const va = a.nodes.reduce(function (s, n) { return s + C4.nodeSortVolume(ctx, n); }, 0);
    const vb = b.nodes.reduce(function (s, n) { return s + C4.nodeSortVolume(ctx, n); }, 0);
    if (vb !== va) return vb - va;
    return a.groupId < b.groupId ? -1 : a.groupId > b.groupId ? 1 : 0;
  });
  if (packer.colCounts.length) packer.nextColumn();
  for (const g of ordered) {
    g.nodes.sort(function (a, b) { return C4.compareNodes(ctx, a, b); });
    let first = true;
    for (const n of g.nodes) {
      packer.place(n, first);
      first = false;
    }
  }
}

C4.computeEdgeGeometry = function (a, b) {
  let d, lx, ly;
  if (b.x >= a.x + a.w) {
    const sx = a.x + a.w, sy = a.y + a.h / 2;
    const ex = b.x, ey = b.y + b.h / 2;
    const dx = Math.max(40, (ex - sx) * 0.45);
    const c1 = sx + dx, c2 = ex - dx;
    d = "M " + sx + " " + sy + " C " + c1 + " " + sy + ", " + c2 + " " + ey + ", " + ex + " " + ey;
    lx = (sx + 3 * c1 + 3 * c2 + ex) / 8;
    ly = (sy + ey) / 2 - 6;
  } else {
    const sx = a.x + a.w, sy = a.y + a.h / 2;
    const ex = b.x + b.w, ey = b.y + b.h / 2;
    const bend = Math.max(sx, ex) + 72;
    d = "M " + sx + " " + sy + " C " + bend + " " + sy + ", " + bend + " " + ey + ", " + ex + " " + ey;
    lx = (sx + 3 * bend + 3 * bend + ex) / 8;
    ly = (sy + ey) / 2 - 6;
  }
  return { d: d, lx: lx, ly: ly };
};

if (typeof module !== "undefined" && module.exports) module.exports = C4;
