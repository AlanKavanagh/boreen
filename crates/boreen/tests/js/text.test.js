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
