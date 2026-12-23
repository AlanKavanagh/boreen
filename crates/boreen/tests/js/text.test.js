"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const C4 = require("../../src/diagram/common.js");
require("../../src/diagram/text.js");

test("truncateMiddle keeps both ends within the character budget", () => {
  assert.equal(C4.truncateMiddle("short", 10), "short");
  assert.equal(C4.truncateMiddle("abcdefghij", 5).length, 5);
  assert.equal(C4.truncateMiddle("abcdefghij", 5), "ab…ij");
  assert.equal(C4.truncateMiddle("abcdefghij", 1), "…");
  assert.equal(C4.truncateMiddle("abcdefghij", 0), "");
});

test("fitLabel includes the change glyph and preserves a fitting suffix", () => {
  const width = 23 * 11 * 0.6;
  const fitted = C4.fitLabel("+ HubTelemetryCollector::collect", width, { fontSize: 11, factor: 0.6 });
  assert.equal(fitted.length, 23);
  assert.ok(fitted.startsWith("+ "));
  assert.ok(fitted.endsWith("::collect"));
  assert.ok(fitted.includes("…"));
});

test("fitLabel middle-truncates the whole label when the suffix exceeds 60 percent", () => {
  const width = 23 * 11 * 0.6;
  const fitted = C4.fitLabel("HubLauncher::occupied_bundle_ports", width, { fontSize: 11, factor: 0.6 });
  assert.ok(fitted.length <= 23);
  assert.ok(fitted.includes("…"));
  assert.ok(!fitted.endsWith("occupied_bundle_ports"));
});

test("fitLabel middle-truncates a long file:line while keeping the line suffix", () => {
  const width = 33 * 10 * 0.6;
  const fitted = C4.fitLabel("tests/integration/hub_launcher_tests.rs:913", width, { fontSize: 10, factor: 0.6 });
  assert.ok(fitted.length <= 33);
  assert.ok(fitted.includes("…"));
  assert.ok(fitted.endsWith(":913"));
});

test("fitLabel reserves padding from the width budget", () => {
  const charWidth = 10 * 0.6;
  const fitted = C4.fitLabel("abcdefghijklmnop", 10 * charWidth, { fontSize: 10, factor: 0.6, padding: 2 * charWidth });
  assert.equal(fitted.length, 8);
});

test("placeCard clamps cards inside pane edges and prefers below-right", () => {
  const below = C4.placeCard(900, 600, { x: 100, y: 100, w: 20, h: 20 }, 200, 100, 8);
  assert.equal(below.x, 128);
  assert.equal(below.y, 128);

  const nearRight = C4.placeCard(900, 600, { x: 880, y: 10, w: 20, h: 20 }, 200, 100, 8);
  assert.ok(nearRight.x >= 8 && nearRight.x + 200 <= 900 - 8);
  assert.ok(nearRight.y >= 8 && nearRight.y + 100 <= 600 - 8);

  const nearBottom = C4.placeCard(900, 600, { x: 10, y: 580, w: 20, h: 20 }, 200, 100, 8);
  assert.ok(nearBottom.x >= 8 && nearBottom.x + 200 <= 900 - 8);
  assert.ok(nearBottom.y >= 8 && nearBottom.y + 100 <= 600 - 8);
});

test("placeCard stays valid when the card is larger than a small pane", () => {
  const pos = C4.placeCard(200, 100, { x: 10, y: 10, w: 20, h: 20 }, 300, 220, 8);
  assert.ok(Number.isFinite(pos.x) && Number.isFinite(pos.y));
  assert.ok(pos.x >= 0 && pos.y >= 0);
  assert.ok(pos.x <= 200 && pos.y <= 100);
});

test("nodeSubline shows collapsed symbol count for stdlib symbol nodes", () => {
  const one = {
    id: "sys:stdlib:rust_std::rust_std",
    kind: "stdlib",
    file: "stdlib/rust_std",
    descendants: [],
    stdlib: { key: "rust_std", label: "Rust std", members: [{ qualified_name: "std::fs::read" }] }
  };
  assert.equal(C4.nodeSubline(one, "symbol"), "1 std symbol");
  const many = Object.assign({}, one, {
    stdlib: {
      key: "rust_std",
      label: "Rust std",
      members: [{ qualified_name: "a" }, { qualified_name: "b" }, { qualified_name: "c" }]
    }
  });
  assert.equal(C4.nodeSubline(many, "symbol"), "3 std symbols");
  const component = {
    id: "sys:stdlib:rust_std",
    kind: "stdlib",
    file: "stdlib/rust_std",
    descendants: [{ change: "added" }, { change: "changed" }],
    stdlib: { key: "rust_std", label: "Rust std" }
  };
  assert.equal(C4.nodeSubline(component, "component"), "+1 -0 ~1 symbols");
});

test("nodeSubline keeps symbol file:line and aggregate change mixes without a prefix", () => {
  const symbol = {
    id: "sys:cont:comp::fn",
    label: "fn",
    file: "tests/integration/hub_launcher_tests.rs",
    line: 913,
    descendants: []
  };
  assert.equal(C4.nodeSubline(symbol, "symbol"), "tests/integration/hub_launcher_tests.rs:913");

  const component = {
    id: "sys:cont:comp",
    change: "changed",
    descendants: [
      { change: "added" }, { change: "added" },
      { change: "removed" },
      { change: "changed" }, { change: "changed" }, { change: "changed" }
    ]
  };
  assert.equal(C4.nodeSubline(component, "component"), "+2 -1 ~3 symbols");
});

function symbol(id, qn, extra) {
  return Object.assign({
    id: id,
    qualified_name: qn,
    label: qn,
    change: "changed",
    file: "src/orders.rs",
    line: 12
  }, extra || {});
}

test("readerLabel produces concise human phrases and cleans implementation noise", () => {
  assert.equal(C4.readerLabel(symbol("s1", "HubTelemetryCollector::collect")), "Collect");
  assert.equal(C4.readerLabel(symbol("s2", "OrderService::create_order")), "Create order");
  assert.equal(C4.readerLabel(symbol("s3", "OrderService::create_order::{{closure}}")), "Create order closure");
  assert.equal(C4.readerLabel(symbol("s4", "<OrderService as Handler>::create_order")), "Create order");
  assert.equal(C4.readerLabel(symbol("s5", "parseHTTPResponse")), "Parse HTTP response");
  assert.equal(C4.readerLabel(symbol("s6", "OrderService::operator<<")), "Left shift");
  assert.equal(C4.readerLabel(symbol("s7", "OrderService::operator()")), "Call");
  assert.equal(C4.readerLabel(symbol("s8", "lambda$main$0")), "Lambda main 0");
  assert.equal(C4.readerLabel(symbol("s9", "app_core::wal::WalSubmitter::flush::h5908f579e9f02cae")), "Flush");
  assert.equal(C4.readerLabel(symbol("s10", "___")), "___", "empty derivation falls back to raw label");
});

test("readerLabels resolves same-name symbols with stable ordered qualifiers", () => {
  const a = symbol("sys:c:p::a", "OrderService::create_order", { file: "src/orders.rs", line: 12 });
  const b = symbol("sys:c:p::b", "BillingService::create_order", { file: "src/billing.rs", line: 20 });
  const c = symbol("sys:c:p::c", "OrderService::create_order", { file: "src/other.rs", line: 30 });
  const d = symbol("sys:c:p::d", "BillingService::refund", { file: "src/billing.rs", line: 40 });
  const labels = C4.readerLabels([a, b, c, d], "symbol");
  assert.equal(labels.get(a.id), "Create order · orders.rs");
  assert.equal(labels.get(b.id), "Create order · BillingService");
  assert.equal(labels.get(c.id), "Create order · other.rs");
  assert.equal(labels.get(d.id), "Refund");

  const narrowed = C4.readerLabels([a, c], "symbol");
  assert.equal(narrowed.get(a.id), "Create order · orders.rs", "labels stay stable when filters hide survivors");
});

test("readerLabels uses location then raw id when owner and stem collide", () => {
  const a = symbol("sys:c:p::a", "OrderService::create_order", { file: "src/orders.rs", line: 12 });
  const b = symbol("sys:c:p::b", "OrderService::create_order", { file: "src/orders.rs", line: 99 });
  const labels = C4.readerLabels([a, b], "symbol");
  assert.equal(labels.get(a.id), "Create order · orders.rs:12");
  assert.equal(labels.get(b.id), "Create order · orders.rs:99");

  const c = symbol("sys:c:p::c", "OrderService::create_order", { file: null, line: null });
  const d = symbol("sys:c:p::d", "OrderService::create_order", { file: null, line: null });
  const noFiles = C4.readerLabels([c, d], "symbol");
  assert.equal(noFiles.get(c.id), "Create order · sys:c:p::c");
  assert.equal(noFiles.get(d.id), "Create order · sys:c:p::d");
});

test("readerLabels leaves aggregate hierarchy labels unchanged", () => {
  const labels = C4.readerLabels([
    { id: "sys:cont:compA", label: "acme/orders/api", change: "changed" },
    { id: "sys:cont:compB", label: "acme/billing/api", change: "added" }
  ], "component");
  assert.equal(labels.get("sys:cont:compA"), "acme/orders/api");
  assert.equal(labels.get("sys:cont:compB"), "acme/billing/api");
});

test("nodePrimaryText combines change glyph and resolved reader label", () => {
  const node = symbol("sys:c:p::a", "OrderService::create_order");
  const labels = new Map([[node.id, "Create order · OrderService"]]);
  assert.equal(C4.nodePrimaryText(node, labels, "~"), "~ Create order · OrderService");
  assert.equal(C4.nodePrimaryText({ kind: "residual", id: "\u0000residual:x", label: "3 minor deltas" }, labels, "~"), "3 minor deltas");
  const fitted = C4.fitLabel(C4.nodePrimaryText(node, labels, "~"), 23 * 11 * 0.6, { fontSize: 11, factor: 0.6 });
  assert.ok(fitted.startsWith("~ "));
  assert.ok(fitted.length <= 23);
});
