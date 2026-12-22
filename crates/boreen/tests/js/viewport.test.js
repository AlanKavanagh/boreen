"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const C4 = require("../../src/diagram/common.js");
require("../../src/diagram/viewport.js");

test("fit view scales a tall layout into the pane with a 24px margin", () => {
  const v = C4.fitView(900, 600, 2688, 8528);
  assert.ok(Math.abs(v.k - 552 / 8528) < 1e-9);
  assert.ok(Math.abs(v.x - (900 - 2688 * v.k) / 2) < 1e-9);
  assert.ok(Math.abs(v.y - (600 - 8528 * v.k) / 2) < 1e-9);
});

test("fit view guards zero or tiny pane and layout sizes", () => {
  const zero = C4.fitView(0, 0, 1000, 1000);
  assert.ok(zero.k > 0 && Number.isFinite(zero.k));
  const tiny = C4.fitView(20, 20, 1000, 1000);
  assert.ok(tiny.k > 0 && Number.isFinite(tiny.k));
  const noLayout = C4.fitView(900, 600, 0, 0);
  assert.ok(noLayout.k > 0 && noLayout.k <= 1);
});

test("auto view fits readable layouts and keeps tall layouts at 1:1", () => {
  const fits = C4.autoView(900, 600, 800, 400, 24);
  assert.ok(fits.k <= 1 && fits.k >= 0.7);
  const tall = C4.autoView(900, 600, 2688, 8528, 24);
  assert.deepEqual(tall, { x: 0, y: 0, k: 1 });
});

test("zoom at keeps the content point under the pointer", () => {
  const view = { x: 0, y: 0, k: 1 };
  const p = { x: 300, y: 200 };
  const next = C4.zoomAt(view, 1.5, p.x, p.y);
  const contentBefore = { x: (p.x - view.x) / view.k, y: (p.y - view.y) / view.k };
  const contentAfter = { x: (p.x - next.x) / next.k, y: (p.y - next.y) / next.k };
  assert.ok(Math.abs(contentBefore.x - contentAfter.x) < 1e-9);
  assert.ok(Math.abs(contentBefore.y - contentAfter.y) < 1e-9);
});

test("zoom out is not blocked by a floor above the fitted scale and never reaches zero", () => {
  const fitted = C4.fitView(900, 600, 2688, 8528);
  assert.ok(fitted.k < 0.1);
  const out = C4.zoomAt(fitted, 1 / 1.1, 450, 300);
  assert.ok(out.k < fitted.k);
  let view = { x: 0, y: 0, k: fitted.k };
  for (let i = 0; i < 2000; i++) {
    view = C4.zoomAt(view, 0.5, 10, 10);
  }
  assert.ok(view.k > 0);
  assert.ok(Number.isFinite(view.k));
  assert.ok(Number.isFinite(view.x));
  assert.ok(Number.isFinite(view.y));
});

test("zoom in clamps at four", () => {
  let view = { x: 0, y: 0, k: 1 };
  for (let i = 0; i < 50; i++) view = C4.zoomAt(view, 1.5, 100, 100);
  assert.equal(view.k, 4);
});

test("zoom to target centres the box at the pane centre", () => {
  const box = { x: 12000, y: 300, w: 220, h: 64 };
  const view = C4.zoomToTarget(900, 600, box);
  assert.equal(view.k, 1.45);
  const centerX = box.x + box.w / 2;
  const centerY = box.y + box.h / 2;
  assert.ok(Math.abs(view.x + centerX * view.k - 450) < 1e-9);
  assert.ok(Math.abs(view.y + centerY * view.k - 300) < 1e-9);
});

test("fallback pointer mapping subtracts the pane origin", () => {
  const p = C4.mapPointer({ left: 40, top: 80 }, 250, 190);
  assert.deepEqual(p, { x: 210, y: 110 });
});
