"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const C4 = require("../../src/diagram/common.js");

function risk(score, production, testChanges, modifier) {
  return {
    score: score,
    production_changes: production,
    test_changes: testChanges,
    modifier: modifier
  };
}

function node(extra) {
  return Object.assign({
    id: "sys:cont:comp::fn",
    change: "changed",
    kind: "function",
    is_context: false,
    risk: risk(3.75, 3, 1, 1.25)
  }, extra || {});
}

test("risk label formats score with two decimals", () => {
  assert.equal(C4.riskLabel(node()), "risk 3.75");
  assert.equal(C4.riskLabel(node({ risk: risk(3.0, 3, 1, 1.0) })), "risk 3.00");
  assert.equal(C4.riskLabel(node({ risk: risk(0.0, 0, 2, 1.5) })), "risk 0.00");
});

test("risk detail text lists counts and coverage modifier", () => {
  assert.equal(
    C4.riskDetailText(risk(3.75, 3, 1, 1.25)),
    "3.75 · 3 production changes, 1 test change · coverage modifier 1.25"
  );
  assert.equal(
    C4.riskDetailText(risk(0.0, 0, 2, 1.5)),
    "0.00 · 0 production changes, 2 test changes · coverage modifier 1.50"
  );
  assert.equal(
    C4.riskDetailText(risk(1.0, 1, 0, 1.0)),
    "1.00 · 1 production change, 0 test changes · coverage modifier 1.00"
  );
  assert.equal(C4.riskDetailText(null), "");
  assert.equal(C4.riskScoreText({ score: Number.NaN }), "0.00");
});

test("riskForNode returns risk only for real node deltas", () => {
  const withRisk = node();
  assert.equal(C4.riskForNode(withRisk), withRisk.risk);
  assert.equal(C4.riskForNode(node({ kind: "residual" })), null);
  assert.equal(C4.riskForNode(node({ is_context: true })), null);
  assert.equal(C4.riskForNode(node({ change: "context" })), null);
  assert.equal(C4.riskForNode(null), null);
});

test("residual and context nodes render no risk label", () => {
  assert.equal(C4.riskLabel(node({ kind: "residual" })), null);
  assert.equal(C4.riskLabel(node({ change: "context", is_context: true })), null);
  assert.equal(C4.riskLabel(node({ is_context: true })), null);
  assert.equal(C4.riskLabel(node({ change: "context" })), null);
});

test("riskForNode returns null for stdlib nodes and missing risk", () => {
  const stdlib = node({ stdlib: { key: "rust_std", label: "Rust std" } });
  assert.equal(C4.riskForNode(stdlib), null);
  assert.equal(C4.riskLabel(stdlib), null);
  assert.equal(C4.riskForNode(node({ risk: undefined })), null);
});
