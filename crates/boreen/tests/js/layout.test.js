"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const C4 = require("../../src/diagram/common.js");
require("../../src/diagram/layout.js");

const ctx = { baseSamples: 1000, targetSamples: 1000 };
const COL_W = 340;
const PAD = 44;

function node(index, wb, wt, layer, extra) {
  const container = "c" + (index % 3);
  const id = layer === "component"
    ? "sys:" + container + ":comp" + index
    : "sys:" + container + ":comp::fn" + index;
  return Object.assign({
    id: id,
    change: "changed",
    system: "sys",
    container: container,
    component: "comp" + index,
    label: id,
    weight_base: wb,
    weight_target: wt,
    is_test: false,
    descendants: []
  }, extra || {});
}

function chain(layer, count) {
  const nodes = [];
  const edges = [];
  for (let i = 0; i < count; i++) {
    nodes.push(node(i, i === 0 ? 10 : 10, 20, layer));
    if (i > 0) {
      edges.push({ from: nodes[i - 1].id, to: nodes[i].id, added: true, weight_base: 0, weight_target: 20 });
    }
  }
  return { nodes: nodes, edges: edges };
}

test("dense six-node chain uses rank mode", () => {
  const input = chain("symbol", 6);
  const geo = C4.computeLayout({ layer: "symbol", nodes: input.nodes, edges: input.edges, ctx: ctx });
  assert.equal(geo.mode, "rank");
  const xs = input.nodes.map((n) => geo.boxes[n.id].x);
  for (let i = 1; i < xs.length; i++) assert.ok(xs[i] > xs[i - 1], "chain progresses left to right");
});

test("sparse graph with two incoming edges among seven nodes uses layer groups", () => {
  const nodes = [];
  for (let i = 0; i < 7; i++) nodes.push(node(i, 5, 5 + i * 2, "symbol"));
  const edges = [
    { from: nodes[0].id, to: nodes[1].id, added: true, weight_base: 0, weight_target: 20 },
    { from: nodes[2].id, to: nodes[3].id, added: true, weight_base: 0, weight_target: 20 }
  ];
  const geo = C4.computeLayout({ layer: "symbol", nodes: nodes, edges: edges, ctx: ctx });
  assert.equal(geo.mode, "layer-group");
});

test("residual-only layout uses layer groups", () => {
  const residual = {
    kind: "residual",
    id: "\u0000residual:sys:c1",
    groupId: "sys:c1",
    label: "2 minor deltas",
    weight_base: 0,
    weight_target: 0,
    summedSharePct: 0.5
  };
  const geo = C4.computeLayout({ layer: "symbol", nodes: [residual], edges: [], ctx: ctx });
  assert.equal(geo.mode, "layer-group");
  assert.ok(geo.boxes[residual.id]);
});

test("residual nodes are placed after ranks in rank mode", () => {
  const input = chain("symbol", 6);
  const residual = {
    kind: "residual",
    id: "\u0000residual:sys:c1",
    groupId: "sys:c1",
    label: "3 minor deltas",
    weight_base: 0,
    weight_target: 0,
    summedSharePct: 0.4
  };
  const geo = C4.computeLayout({ layer: "symbol", nodes: input.nodes.concat([residual]), edges: input.edges, ctx: ctx });
  assert.equal(geo.mode, "rank");
  assert.ok(geo.boxes[residual.id]);
  const maxChainX = Math.max(...input.nodes.map((n) => geo.boxes[n.id].x));
  assert.ok(geo.boxes[residual.id].x > maxChainX);
});

test("group boundaries share a column with a vertical gap", () => {
  const nodes = [];
  for (let i = 0; i < 8; i++) nodes.push(node(i, 10, 20, "symbol", { container: "cA", id: "sys:cA:comp::a" + i }));
  for (let i = 0; i < 4; i++) nodes.push(node(i, 10, 15, "symbol", { container: "cB", id: "sys:cB:comp::b" + i }));
  const geo = C4.computeLayout({ layer: "symbol", nodes: nodes, edges: [], ctx: ctx });
  assert.equal(geo.mode, "layer-group");
  assert.equal(geo.maxColumn, 6);
  const a = nodes.filter((n) => n.id.includes(":cA:")).map((n) => geo.boxes[n.id]);
  const b = nodes.filter((n) => n.id.includes(":cB:")).map((n) => geo.boxes[n.id]);
  assert.equal(new Set(a.concat(b).map((box) => box.x)).size, 2);
  const bColumnX = Math.min(...b.map((box) => box.x));
  const lastAInColumn = a.filter((box) => box.x === bColumnX).reduce((m, box) => Math.max(m, box.y), 0);
  const firstB = b.reduce((m, box) => Math.min(m, box.y), Infinity);
  assert.ok(firstB - lastAInColumn >= 96 + 36, "group boundary adds a gap inside the column");
  assert.ok(Math.min(...b.map((box) => box.x)) === Math.min(...a.map((box) => box.x)) + COL_W);
});

test("14 node stream wraps into columns of six", () => {
  const nodes = [];
  for (let i = 0; i < 14; i++) nodes.push(node(i, 1, 1 + i, "symbol", { id: "sys:c0:comp::s" + i }));
  const geo = C4.computeLayout({ layer: "symbol", nodes: nodes, edges: [], ctx: ctx });
  assert.deepEqual(geo.columns, [6, 6, 2]);
  assert.equal(geo.maxColumn, 6);
});

test("rank wrapping uses one region per rank with columns of at most six", () => {
  const rank0 = [node(0, 10, 20, "symbol", { id: "sys:c0:comp::r0" }), node(1, 10, 20, "symbol", { id: "sys:c0:comp::r1" }), node(2, 10, 20, "symbol", { id: "sys:c0:comp::r2" })];
  const rank1 = [];
  for (let i = 0; i < 8; i++) rank1.push(node(i, 10, 20, "symbol", { id: "sys:c0:comp::t" + i }));
  const edges = [];
  for (let i = 0; i < 8; i++) {
    edges.push({ from: rank0[0].id, to: rank1[i].id, added: true, weight_base: 0, weight_target: 20 });
  }
  const nodes = rank0.concat(rank1);
  const geo = C4.computeLayout({ layer: "symbol", nodes: nodes, edges: edges, ctx: ctx });
  assert.equal(geo.mode, "rank");
  assert.deepEqual(geo.columns, [3, 6, 2]);
  const maxRank0X = Math.max(...rank0.map((n) => geo.boxes[n.id].x));
  const minRank1X = Math.min(...rank1.map((n) => geo.boxes[n.id].x));
  assert.ok(minRank1X > maxRank0X, "second rank starts in its own column region");
  const rank1Cols = new Set(rank1.map((n) => geo.boxes[n.id].x));
  assert.equal(rank1Cols.size, 2);
});


test("a 25 node rank wraps into five columns", () => {
  const root = node(0, 10, 20, "symbol", { id: "sys:c0:comp::root" });
  const rank = [];
  const edges = [];
  for (let i = 0; i < 25; i++) {
    const n = node(i, 10, 20, "symbol", { id: "sys:c0:comp::w" + i });
    rank.push(n);
    edges.push({ from: root.id, to: n.id, added: true, weight_base: 0, weight_target: 20 });
  }
  const geo = C4.computeLayout({ layer: "symbol", nodes: [root].concat(rank), edges: edges, ctx: ctx });
  assert.equal(geo.mode, "rank");
  assert.ok(geo.columns.every((c) => c <= 6));
  const rankColumns = geo.columns.slice(1);
  assert.equal(rankColumns.length, 5);
  assert.deepEqual(rankColumns, [6, 6, 6, 6, 1]);
});

test("layout is deterministic and boxes every node", () => {
  const input = chain("symbol", 10);
  const a = C4.computeLayout({ layer: "symbol", nodes: input.nodes, edges: input.edges, ctx: ctx });
  const b = C4.computeLayout({ layer: "symbol", nodes: input.nodes, edges: input.edges, ctx: ctx });
  assert.deepEqual(a.boxes, b.boxes);
  for (const n of input.nodes) assert.ok(a.boxes[n.id]);
  assert.equal(a.maxColumn <= 6, true);
});

test("computeEdgeGeometry returns finite routes for same-column and cross-column boxes", () => {
  const a = { x: PAD, y: 100, w: 220, h: 64 };
  const sameColumn = { x: PAD, y: 196, w: 220, h: 64 };
  const nextColumn = { x: PAD + COL_W, y: 100, w: 220, h: 64 };
  const g1 = C4.computeEdgeGeometry(a, sameColumn);
  const g2 = C4.computeEdgeGeometry(a, nextColumn);
  for (const g of [g1, g2]) {
    assert.equal(typeof g.d, "string");
    assert.ok(Number.isFinite(g.lx));
    assert.ok(Number.isFinite(g.ly));
  }
  assert.notEqual(g1.d, g2.d);
});
