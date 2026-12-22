"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const C4 = require("../../src/diagram/common.js");

test("ignored delta total sums node and edge ignored counts", () => {
  assert.equal(C4.ignoredDeltaTotal({}), 0);
  assert.equal(C4.ignoredDeltaTotal({
    ignored: {
      symbol_nodes_added: 1,
      symbol_nodes_removed: 2,
      symbol_nodes_changed: 3,
      symbol_edges_added: 4,
      symbol_edges_removed: 5
    }
  }), 15);
});

test("ignored low-support note names count and model threshold", () => {
  const summary = {
    ignored: {
      symbol_nodes_added: 1,
      symbol_nodes_removed: 0,
      symbol_nodes_changed: 1,
      symbol_edges_added: 1,
      symbol_edges_removed: 0
    }
  };
  assert.equal(
    C4.ignoredLowSupportNote(summary, { materiality_pct: 1.0 }),
    "3 low-support symbol deltas ignored below 1% support"
  );
  assert.equal(
    C4.ignoredLowSupportNote({ ignored: { symbol_nodes_added: 1 } }, { materiality_pct: 2.5 }),
    "1 low-support symbol delta ignored below 2.5% support"
  );
  assert.equal(C4.ignoredLowSupportNote({}, { materiality_pct: 1 }), "");
});

test("no significant changes text distinguishes ignored low-support deltas", () => {
  const summary = { ignored: { symbol_nodes_changed: 2, symbol_edges_added: 1 } };
  assert.equal(
    C4.noSignificantChangesText(summary, { materiality_pct: 1.0 }),
    "No significant profile-observed changes. 3 low-support symbol deltas ignored below 1% support."
  );
  assert.equal(
    C4.noSignificantChangesText({}, { materiality_pct: 1.0 }),
    "No profile-observed changes."
  );
});
