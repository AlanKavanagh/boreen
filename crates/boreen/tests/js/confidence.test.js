"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const C4 = require("../../src/diagram/common.js");
require("../../src/diagram/text.js");
require("../../src/diagram/metrics.js");
require("../../src/diagram/confidence.js");

function model(extra) {
  return Object.assign({
    inputs: {},
    summary: { base_samples: 53866, target_samples: 53872 }
  }, extra || {});
}

test("fixture move 0 of 53,866 to 1,066 of 53,872 has approximate 95% bounds", () => {
  const interval = C4.shareDeltaInterval(0, 1066, 53866, 53872);
  assert.equal(interval.available, true);
  assert.ok(Math.abs(interval.deltaPp - 1.9788) < 0.001);
  assert.ok(Math.abs(interval.lowPp - 1.8643) < 0.001);
  assert.ok(Math.abs(interval.highPp - 2.0998) < 0.001);
  assert.equal(interval.spansZero, false);
  assert.equal(C4.intervalText(interval), "+1.98 pp (95% approx. +1.86 to +2.10)");
});

test("small move spanning zero is marked within sampling noise", () => {
  const interval = C4.shareDeltaInterval(1, 0, 53866, 53872);
  assert.equal(interval.available, true);
  assert.equal(interval.spansZero, true);
  assert.ok(C4.intervalText(interval).includes("within sampling noise"));
});

test("zero counts with positive totals still produce nonzero bounds", () => {
  const interval = C4.shareDeltaInterval(0, 0, 100, 100);
  assert.equal(interval.available, true);
  assert.ok(interval.lowPp < 0);
  assert.ok(interval.highPp > 0);
  assert.equal(interval.spansZero, true);
});

test("out-of-range shares are rejected instead of clamped", () => {
  assert.deepEqual(C4.shareDeltaInterval(101, 0, 100, 100), { available: false, reason: "out_of_range" });
  assert.deepEqual(C4.shareDeltaInterval(0, -1, 100, 100), { available: false, reason: "out_of_range" });
  assert.deepEqual(C4.shareDeltaInterval(0, 101, 100, 100), { available: false, reason: "out_of_range" });
});

test("missing or zero totals return unavailable", () => {
  assert.deepEqual(C4.shareDeltaInterval(0, 0, 0, 100), { available: false, reason: "missing_totals" });
  assert.deepEqual(C4.shareDeltaInterval(0, 0, 100, Number.NaN), { available: false, reason: "missing_totals" });
  assert.equal(C4.intervalText(C4.shareDeltaInterval(0, 0, 0, 100)), "sampling interval unavailable");
});

test("sampling applicability is restricted to count-like symbol-layer real deltas", () => {
  const countModel = model();
  const symbolNode = { change: "changed", weight_base: 0, weight_target: 1066 };
  const symbolEdge = { change: "added", added: true, weight_base: 0, weight_target: 1007 };

  const applicableNode = C4.samplingApplicability("node", "symbol", countModel, symbolNode);
  assert.equal(applicableNode.applicable, true);
  assert.equal(C4.samplingText("node", "symbol", countModel, symbolNode), "+1.98 pp (95% approx. +1.86 to +2.10)");

  const applicableEdge = C4.samplingApplicability("edge", "symbol", countModel, symbolEdge);
  assert.equal(applicableEdge.applicable, true);

  const aggregate = { change: "changed", weight_base: 0, weight_target: 60443 };
  assert.equal(C4.samplingApplicability("node", "container", countModel, aggregate).text, "sampling interval not applicable");
  assert.equal(C4.samplingText("node", "container", countModel, aggregate), "sampling interval not applicable");

  const context = { change: "context", is_context: true, weight_base: 0, weight_target: 0 };
  assert.equal(C4.samplingApplicability("node", "symbol", countModel, context).text, "sampling interval not applicable");

  const residual = { kind: "residual", change: "context", weight_base: 0, weight_target: 0 };
  assert.equal(C4.samplingApplicability("node", "symbol", countModel, residual).text, "sampling interval not applicable");

  const timedModel = model({ inputs: { base_format: "speedscope" } });
  assert.equal(C4.samplingApplicability("node", "symbol", timedModel, symbolNode).text, "sampling interval not applicable");
});

test("zero or missing totals show sampling interval unavailable", () => {
  const noTotals = model({ summary: { base_samples: 0, target_samples: 100 } });
  const node = { change: "changed", weight_base: 0, weight_target: 1 };
  const status = C4.samplingApplicability("node", "symbol", noTotals, node);
  assert.equal(status.applicable, false);
  assert.equal(status.reason, "missing_totals");
  assert.equal(status.text, "sampling interval unavailable");
  assert.equal(C4.samplingText("node", "symbol", noTotals, node), "sampling interval unavailable");
});

test("out-of-range symbol weights are not given numeric bounds", () => {
  const m = model({ summary: { base_samples: 100, target_samples: 100 } });
  const node = { change: "changed", weight_base: 0, weight_target: 200 };
  assert.deepEqual(C4.shareDeltaInterval(0, 200, 100, 100), { available: false, reason: "out_of_range" });
  const status = C4.samplingApplicability("node", "symbol", m, node);
  assert.equal(status.applicable, false);
  assert.equal(status.text, "sampling interval unavailable");
});
