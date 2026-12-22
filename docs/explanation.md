# How Boreen compares profiles

Each side of a diff becomes a directed profile graph. Boreen compares the graphs by presence and normalizes weights so runs of different length remain comparable.

## Nodes, edges, and weights

- **Nodes:** symbols observed in resolved frames.
- **Edges:** adjacent resolved symbol pairs after duplicate collapse.
- **Weights:** stack sample counts aggregated per symbol and edge.

Boreen adds or removes nodes by presence and marks a node changed when its incident edges change. It adds or removes edges by endpoint pair only. A change in raw sample weight never adds or removes an edge.

Every node and edge also carries its share of total profile samples. The report compares raw counts as normalized percentages and percentage-point (`pp`) deltas across runs of different length.

Rollups cover `system`, `container`, `component`, and `symbol`. Rollups omit self-edges. Boreen marks a parent node changed when descendants change, but a layer is only applicable when it has an added or removed node or an added or removed rolled-up edge.

## Node risk scores

Each node delta carries a `risk` object with `score`, `production_changes`, `test_changes`, and `modifier`:

- `production_changes` counts changed non-test symbols in the node's scope, including added, removed, and changed symbols. `test_changes` counts changed test and benchmark symbols (`is_test`, which includes `benches` and `benchmarks`). Symbol-layer nodes count themselves. Component, container, and system nodes count descendant symbol deltas.
- `score` is `production_changes / max(test_changes, 1) * modifier`, rounded to two decimals from full precision. Zero and one test changes share the denominator `1`, so the first test change does not lower the score.
- `modifier` is `1.0` when applicable-side coverage is `covered`, `unknown`, or absent. It is `1.25` for `partial` and `1.5` for `uncovered`. The report uses target coverage for added and changed nodes, falls back to base only when target coverage is absent, and uses base coverage for removed nodes.
- The risk object names the field `modifier`, so output without coverage reports still contains no `coverage` keys.

Boreen scores each node and scope separately, so scores are not comparable across layers. The same symbol contributes to its symbol, component, container, and system nodes. The system node aggregates repository-wide deltas including separate `tests` containers, while production container and component nodes do not. Residual and context nodes display no risk score.

The graph shows `risk <score>` on a dedicated line of each real node box with two decimals. The details panel shows a `Risk` row such as `3.75 · 3 production changes, 1 test change · coverage modifier 1.25`.

## Sampling uncertainty

Sample counts are weighted stack counts from a single capture, not repeated runs. The report shows approximate 95% sampling intervals only for count-like symbol-layer node and edge deltas. It combines Wilson per-side score intervals with the Newcombe difference method.

Aggregate layers, context and residual nodes, and timed or arbitrary weight captures show no numeric interval. The intervals assume independent samples. Correlated stacks can make them too narrow, and the intervals do not measure run-to-run stability.
