# How Boreen compares profiles

Each side of a diff becomes a directed profile graph. Boreen compares the graphs by presence and normalizes weights so runs of different length remain comparable.

## Nodes, edges, and weights

- **Nodes:** symbols observed in resolved frames.
- **Edges:** adjacent resolved symbol pairs after duplicate collapse.
- **Weights:** stack sample counts aggregated per symbol and edge.

Before topology classification, Boreen filters each side's observed graph to supported symbol nodes and edges. An item is supported when its share of that side's total samples is at least `defaults.materiality_pct` (`--min-share`, default `1.0`). A threshold of `0` treats every observed item as supported and restores all observed topology. A supported edge's endpoint nodes carry at least the edge weight, so endpoints remain supported.

Boreen adds or removes nodes from supported presence and marks a supported node changed when its supported incident edges change. It adds or removes edges from supported edge sets only. A change in raw sample weight never adds or removes an edge. Low-support symbol differences are not classified. Boreen counts them by kind in the optional `summary.ignored` block and leaves them out of layer rollups. Observed counts in the summary (`base_symbols`, `target_symbols`, `base_edges`, `target_edges`, frames, and sample totals) still cover the full observed graphs.

Every node and edge also carries its share of total profile samples. The report compares raw counts as normalized percentages and percentage-point (`pp`) deltas across runs of different length.

Rollups cover `system`, `container`, `component`, and `symbol`. Rollups use supported topology and omit self-edges. Boreen marks a parent node changed when supported descendants change, but a layer is only applicable when it has an added or removed supported node or an added or removed rolled-up supported edge. Low-support differences cannot mark parent nodes changed, contribute to risk counts, or make a layer applicable. The report's Min share control filters supported deltas into residuals. Lowering it cannot restore ignored low-support differences. Rebuild with a lower `--min-share` or `0` to include them.

## Node risk scores

Each node delta carries a `risk` object with `score`, `production_changes`, `test_changes`, and `modifier`:

- `production_changes` counts changed non-test symbols in the node's scope, including added, removed, and changed symbols. `test_changes` counts changed test and benchmark symbols (`is_test`, which includes `benches` and `benchmarks`). Symbol-layer nodes count themselves. Component, container, and system nodes count descendant symbol deltas.
- `score` is `production_changes / max(test_changes, 1) * modifier`, rounded to two decimals from full precision. Zero and one test changes share the denominator `1`, so the first test change does not lower the score.
- `modifier` is `1.0` when applicable-side coverage is `covered`, `unknown`, or absent. It is `1.25` for `partial` and `1.5` for `uncovered`. The report uses target coverage for added and changed nodes, falls back to base only when target coverage is absent, and uses base coverage for removed nodes.
- The risk object names the field `modifier`, so output without coverage reports still contains no `coverage` keys.

Boreen scores each node and scope separately, so scores are not comparable across layers. The same symbol contributes to its symbol, component, container, and system nodes. The system node aggregates repository-wide deltas including separate `tests` containers, while production container and component nodes do not. Residual and context nodes display no risk score.

The graph shows `risk <score>` on a dedicated line of each real node box with two decimals. The details panel shows a `Risk` row such as `3.75 · 3 production changes, 1 test change · coverage modifier 1.25`.

## Reading the report view

View filters never change the diff model or supported topology. Node and edge change-kind filters are report-only controls. They hide matching deltas from graph, brief, triage, details, Find, and status counts. Hiding a node kind leaves allowed edges visible and draws their endpoints as context nodes. The hidden-delta ledger attributes each excluded symbol delta once to the first filter stage that removes it, in order: coverage, hidden tests, change kinds, focus, file filter, materiality, minimum edge weight, then top-N. At a layer's own partition, drawn non-context delta nodes plus the ledger's hidden node counts equal the layer model node count. Drawn edges plus hidden edge counts equal the layer model edge count. Residual nodes represent ledger-hidden materiality deltas and context nodes represent neither side. Build-time low-support exclusions appear as an informational ledger entry outside the layer total because they never enter the layer model.

Boreen derives reader-facing labels from symbol names for graph boxes. The raw qualified identity stays in the identity card, accessible name, inspector, triage, Find, and JSON. The resolver disambiguates collisions deterministically from the full layer model, so changing filters does not rename surviving boxes. Residual labels and sub-lines keep folded counts and split node and edge change mixes. The sub-line names node and edge counts separately so the reader can tell which kind was hidden.

## Sampling uncertainty

Sample counts are weighted stack counts from a single capture, not repeated runs. The report shows approximate 95% sampling intervals only for count-like symbol-layer node and edge deltas. It combines Wilson per-side score intervals with the Newcombe difference method.

Aggregate layers, context and residual nodes, and timed or arbitrary weight captures show no numeric interval. The intervals assume independent samples. Correlated stacks can make them too narrow, and the intervals do not measure run-to-run stability.
