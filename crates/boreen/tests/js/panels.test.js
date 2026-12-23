"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const C4 = require("../../src/diagram/common.js");
require("../../src/diagram/text.js");
require("../../src/diagram/metrics.js");
require("../../src/diagram/confidence.js");
require("../../src/diagram/partition.js");

function loadPanels() {
  const source = fs.readFileSync(path.join(__dirname, "../../src/diagram/panels.js"), "utf8");
  const context = { C4View: C4, console: console };
  context.globalThis = context;
  vm.createContext(context);
  vm.runInContext(source + "\n;globalThis.__panels = { fileGroups: fileGroups, topFileGroups: topFileGroups, sameFiles: sameFiles };", context, {
    filename: "panels.js"
  });
  return context;
}

test("fileGroups skips synthetic stdlib files", () => {
  const context = loadPanels();
  context.summary = { base_samples: 100, target_samples: 100 };
  const groups = context.__panels.fileGroups([
    { id: "repo:core:app::run", file: "src/app.rs", weight_base: 10, weight_target: 20 },
    { id: "repo:core:app::other", file: "src/app.rs", weight_base: 5, weight_target: 5 },
    {
      id: "repo:stdlib:rust_std::rust_std",
      file: "stdlib/rust_std",
      stdlib: { key: "rust_std", label: "Rust std" },
      weight_base: 0,
      weight_target: 50
    }
  ]);
  assert.equal(groups.length, 1);
  assert.equal(groups[0].file, "src/app.rs");
  assert.equal(groups[0].count, 2);
  assert.equal(groups[0].topNode.id, "repo:core:app::run");
});

test("topFileGroups returns at most three files ranked by share move", () => {
  const context = loadPanels();
  context.summary = { base_samples: 100, target_samples: 100 };
  context.state = { hideTests: false, coverageOnly: false, nodeKinds: { added: true, changed: true, removed: true } };
  context.symbolLayer = () => ({
    layer: "symbol",
    nodes: [
      { id: "repo:core:app::big", change: "changed", file: "src/big.rs", weight_base: 0, weight_target: 40 },
      { id: "repo:core:app::mid", change: "changed", file: "src/mid.rs", weight_base: 0, weight_target: 30 },
      { id: "repo:core:app::small", change: "changed", file: "src/small.rs", weight_base: 0, weight_target: 20 },
      { id: "repo:core:app::tiny", change: "changed", file: "src/tiny.rs", weight_base: 0, weight_target: 10 }
    ],
    edges_added: [],
    edges_removed: []
  });
  const groups = context.__panels.topFileGroups();
  assert.equal(Array.from(groups, (g) => g.file).join(","), "src/big.rs,src/mid.rs,src/small.rs");
});

test("sameFiles ignores order and length changes", () => {
  const context = loadPanels();
  assert.equal(context.__panels.sameFiles(["src/b.rs", "src/a.rs"], ["src/a.rs", "src/b.rs"]), true);
  assert.equal(context.__panels.sameFiles(["src/a.rs"], ["src/a.rs", "src/b.rs"]), false);
  assert.equal(context.__panels.sameFiles([], ["src/a.rs"]), false);
});
