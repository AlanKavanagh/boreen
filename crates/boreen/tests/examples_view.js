"use strict";
const fs = require("node:fs");
const C4 = require("../src/diagram/common.js");
require("../src/diagram/partition.js");

const modelPath = process.argv[2];
const layerName = process.argv[3] || "symbol";
const hideTests = process.argv[4] === "true";
const model = JSON.parse(fs.readFileSync(modelPath, "utf8"));
const layer = model.layers[layerName];
const ctx = {
  baseSamples: model.summary.base_samples,
  targetSamples: model.summary.target_samples
};
const state = {
  layer: layerName,
  focus: "",
  hideTests,
  coverageOnly: false,
  materialOnly: model.defaults.materiality_pct > 0,
  materialityPct: model.defaults.materiality_pct,
  minEdgeWeight: 0,
  topN: 0,
  promotedNodes: new Set(),
  promotedEdges: new Set(),
  selected: null,
  selectedEdge: null
};
const partition = C4.partitionLayer(layer, state, ctx);
process.stdout.write(JSON.stringify({
  residualNodes: partition.residualNodes,
  hidden: C4.hiddenTestSummary(layer, state, ctx),
  nodeIds: partition.nodes.map(function (n) { return n.id; })
}));
