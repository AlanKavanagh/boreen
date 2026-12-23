# Boreen reference

Boreen reads two profile captures, resolves frames into a C4-inspired hierarchy, and emits an execution diff report as HTML and JSON.

## Command

```sh
boreen diff <BASE_PROFILE> <TARGET_PROFILE> [OPTIONS]
```

| Flag | Meaning |
| --- | --- |
| `<BASE_PROFILE> <TARGET_PROFILE>` | Positional profile captures in folded or adapter format |
| `--base-format <ID>` / `--target-format <ID>` | Explicit adapter for one side. Auto-detected when omitted |
| `--repo <PATH>` | Repository root for hierarchy naming and automatic ctags |
| `--base-rev <REF>` / `--target-rev <REF>` | Git revisions to ctags through `git archive`. Defaults to the working tree |
| `--base-ctags <FILE>` / `--target-ctags <FILE>` | Explicit Universal Ctags JSON for resolution enrichment |
| `--ctags-bin <PATH>` | Explicit Universal Ctags binary for automatic generation |
| `--html <FILE>` | HTML report path. `-` writes to stdout. Defaults to `boreen-diff.html` when no `--json` is given |
| `--json <FILE>` | JSON model path. `-` writes to stdout |
| `--system-name <NAME>` | Override the single system name. Defaults to the repository directory basename |
| `--base-capture <TEXT>` / `--target-capture <TEXT>` | Provenance notes shown in the header and details |
| `--base-coverage <FILE>` / `--target-coverage <FILE>` | Optional per-side LCOV `.info` coverage tracefile. Omitting both keeps output unchanged |
| `--hide-tests` | Explicitly hide test and benchmark symbols. This is already the default |
| `--show-tests` | Include test and benchmark symbols in the default report view. Conflicts with `--hide-tests` |
| `--min-share <PCT>` | Support and materiality threshold as percent of each side's total samples. Observed symbol nodes and edges below it are excluded from topology deltas and rollups. Defaults to `1.0`. `0` disables support gating and restores all observed topology |

### Command examples

Explicit ctags files work outside any git repository:

```sh
boreen diff base.folded target.folded \
  --base-ctags base.ctags.json --target-ctags target.ctags.json \
  --html diff.html --json diff.json
```

Auto-generate ctags from a repository at two git revisions:

```sh
boreen diff base.folded target.folded \
  --repo ../my-repo --base-rev HEAD~10 --target-rev HEAD \
  --base-capture "gauntlet suite, sample 1ms, HEAD~10" \
  --target-capture "gauntlet suite, sample 1ms, HEAD" \
  --min-share 1.0 \
  --html diff-report.html --json diff-report.json
```

Include test and benchmark symbols:

```sh
boreen diff base-tests.folded target-tests.folded \
  --base-ctags base.ctags.json --target-ctags target.ctags.json \
  --show-tests --html tests-report.html
```

Auto ctags over the current working tree without revisions:

```sh
boreen diff base.folded target.folded --repo . --html diff.html
```

Add LCOV coverage for either or both sides:

```sh
boreen diff base.folded target.folded \
  --base-ctags base.ctags.json --target-ctags target.ctags.json \
  --base-coverage base.info --target-coverage target.info \
  --html diff-with-coverage.html --json diff-with-coverage.json
```

## Inputs

Boreen reads standard profiler outputs through adapters. Each adapter normalizes samples into weighted root-to-leaf stacks with optional frame metadata.

### Adapter formats

| Adapter id | Input | Notes |
| --- | --- | --- |
| `folded` | Folded stacks (`frameA;frameB count`) | Name-only frames require ctags |
| `pprof` | Gzip-compressed pprof protobuf | Carries function, file, and start line metadata. Demangles Rust legacy and v0 symbol names with hash suffixes stripped and prefers pprof's readable `name`. Enforces a 64 MiB decompression limit. Reverses leaf-first location chains and inline line lists. Skips functionless locations |
| `cpuprofile` | Chrome, V8, or Node `.cpuprofile` JSON | Builds stacks from `children` with a `parent` fallback. Drops `(root)`, `(program)`, `(idle)`, and `(garbage collector)`. Converts zero-based `lineNumber` to one-based and negative values to absent |
| `speedscope` | Speedscope sampled or evented JSON | Reads `shared.frames` name, file, and line. Converts time weights and event intervals to integer nanoseconds. Rejects mixed time and non-time units |
| `perf-script` | Linux `perf script` text | Uses the period after the header colon as the weight, default 1. Reverses indented leaf-first callchains. Strips `+0x` symbol offsets. Skips unsymbolized frames |
| `jfr-json` | `jfr print --json` output | Uses `jdk.ExecutionSample` events with weight 1 and ignores other events. Reverses stack traces and maps class to scope and method to name. Source file paths are absent, so coverage is unknown without ctags |

Without a format flag, detection checks gzip magic for `pprof`, then JSON root markers for `speedscope`, `cpuprofile`, and `jfr-json`, then `perf-script` headers with indented callchains, then structured extensions (`.pprof`, `.cpuprofile`, `.speedscope.json`, `.jfr.json`, `.perf`). Everything else selects `folded`, including empty, comment-only, and malformed folded files. JSON input with no marker match or with multiple matches fails and asks for an explicit format flag.

### Adapter metadata and ctags

Adapter frames can carry a raw name, qualified name, scope, file path, line, kind, signature, and a test or benchmark hint. Resolution prefers adapter metadata and fills missing fields from ctags. Adapter values win when both sources exist. `ctags_used` is true only when ctags resolved a frame or filled a missing field.

With a file path, hierarchy uses the container and component rules below. `--repo` strips a matching repository prefix from absolute paths. An external path falls back to the file name so the root container and, without a scope, the file stem derive the component. Without a file path, the root container holds the component named by the last scope segment. This keeps JFR class names such as `com.acme.OrderService` in component `OrderService`. Relative layouts such as `src/...` and `<crate>/src/...` keep their existing hierarchy.

Folded and `perf-script` captures are name-only, so they require Universal Ctags. Metadata-rich `pprof`, `cpuprofile`, and `jfr-json` captures skip ctags discovery when no ctags flag is given. `--ctags-bin` or `BOREEN_CTAGS` points at the ctags binary.

When no ctags flag is given and every sampled frame has file or scope metadata, Boreen skips ctags loading. For runs that use a non-folded adapter or an explicit format flag, Boreen records `base_format`, `target_format`, `base_ctags_used`, and `target_ctags_used` in the JSON inputs and shows them in the report overview. Flagless folded runs omit those fields and keep the previous JSON shape.

### Folded profiles

The `folded` adapter parses each non-comment line as `frameA;frameB;frameC count`:

```text
# collected with sample/perf/bpftrace and folded
create_order;verify_payment 320
create_order;run_job;verify_payment 45
create_order;create_order;run_job 3
```

- Blank lines and `#` comments are ignored. Identical frame sequences are aggregated.
- Weights are non-negative integers. Sample weights are metadata, not edge identity.
- Boreen resolves frames against that side's ctags only:
  1. Exact qualified name (`scope::name` or `scope.name`), with a trailing `()` stripped.
  2. Unique unqualified name.
  3. Runtime Rust paths: strip `::h<hex>` hashes and `::{{closure}}` or `_$u7b$$u7b$closure$u7d$$u7d$` suffixes, match qualified and name suffixes, and disambiguate same-named methods with module path segments against ctags file paths.
  4. Boreen drops unresolved or ambiguous frames.
- Consecutive resolved duplicates collapse. `A;A;B` becomes `A;B`.

### Ctags JSON

Boreen reads Universal Ctags JSON lines from `--output-format=json --fields=+nKS`. It uses `name`, `path`, optional `line`, `kind`, `scope`, and `signature`. Ctags is optional enrichment when adapter metadata covers frame identity and hierarchy. Explicit ctags flags still load it. Malformed JSON errors name the side and line.

### LCOV coverage

`--base-coverage` and `--target-coverage` accept LCOV `.info` tracefiles for their respective side. Captures without file paths, such as `jfr-json`, report unknown coverage unless ctags supplies files.

Supported records are `SF:<path>`, `DA:<line>,<hits>[,<checksum>]`, `FN:<line>,<name>`, `FNDA:<hits>,<name>`, `LF`, `LH`, `FNF`, `FNH`, and `end_of_record`. Boreen ignores unknown records and blank lines. Duplicate `SF` blocks for the same normalized path merge. Malformed known records error with the side, coverage file label, and 1-based line number. Missing files name the side and path.

Boreen maps coverage to that side's resolved symbols from adapter metadata or ctags:

- `DA` lines attribute to the symbol in the same normalized file whose start line is the nearest at or before the line, bounded by the next symbol's start line. Boreen skips symbols without a line. Metadata-only captures include only sampled symbols, so unsampled functions in the same file can attribute to a preceding sampled symbol.
- `FNDA` names match an exact `qualified_name` first, then a unique unqualified `name` in the same file. Boreen ignores ambiguous or unmatched names.
- Boreen ignores records for files or lines with no matching resolved symbol and does not fail the run. Summary totals report matched and unmatched files.
- Each symbol is `covered` (all recorded lines hit), `partial` (some hit), `uncovered` (none hit), or `unknown` (no mapped records). Boreen preserves line and optional function counts.

Node coverage rolls covered and total line counts up per layer (component, container, and system) and classifies by percentage. `0%` is uncovered, `100%` is covered, and anything between is partial. Missing data is unknown. Added and changed nodes show target coverage. Removed nodes show base coverage. Changed nodes retain both sides.

Boreen derives edge coverage from endpoint line coverage on the side where the edge exists. Both endpoints covered gives `covered`. Both endpoints known with at least one at zero gives `uncovered`. Otherwise it is `unknown`. This is an endpoint approximation, not call or branch coverage.

## Automatic hierarchy

Boreen uses a C4-inspired hierarchy. A standalone repository or binary is one **System**. Crates and top-level buckets are **Containers**. Modules, files, or scopes are **Components**. Resolved symbols from adapter metadata or ctags are **Symbols**.

| Path pattern | System | Container | Component |
| --- | --- | --- | --- |
| `src/...` | `--system-name` or repository basename | Root package name from `Cargo.toml` `[package]`, fallback `core` | Top scope or file stem |
| `crates/<name>/...` | Same | `<name>` | Top scope or file stem |
| `<crate>/src/...` (for example `billing-service/src/...`) | Same | `<crate>` | Top scope or file stem |
| `tests/`, `benches/`, `examples/` | Same | `tests`, `benches`, or `examples` | File stem |
| `main.py` or `src/main.py` | Same | Root container | `main` |
| Rust stdlib synthetic node | Same | `stdlib` | Library key: `rust_std`, `rust_core`, `rust_alloc`, or `rust_proc_macro` |

IDs join as `system:container:component` and `system:container:component::qualified_symbol`. Boreen replaces `:`, `/`, `\`, and whitespace with `_`. If the same qualified symbol appears in multiple files, each ID gets `@<sanitized-file>` so both remain inspectable and runtime module paths can disambiguate them.

Rust standard library frames classify as stdlib before path normalization when a qualified name, scope plus name, or name starts with `std::`, `core::`, `alloc::`, or `proc_macro::`, or when a raw file path contains `library/std/src/`, `library/core/src/`, `library/alloc/src/`, or `library/proc_macro/src/` (with backslash normalization). A folded name that classifies as stdlib still resolves without a ctags match; a ctags project match wins. Classification is Rust-only for now. Third-party crates such as `serde_json` remain project symbols. Before graph aggregation Boreen collapses all members of each library into one synthetic node per library: container `stdlib`, component and name `<key>`, ID `<system>:stdlib:<key>::<key>`, qualified name and label `<key>`, file `stdlib/<key>`, kind `stdlib`, and `is_test: false`. The original raw symbol metadata stays available for member listings. Support gating and all layer rollups use the collapsed graph, so internal stdlib churn disappears and a callback path `app -> std -> app` remains as two edges through the synthetic node.

Boreen also marks test and benchmark symbols (`tests/`, `benches/`, `test_*`, `*_test.*`, `*.spec.*`, and test scopes) so the report can hide them. Reports hide tests and benchmarks by default (`defaults.hide_tests: true`). `--show-tests` includes them. `--hide-tests` is accepted as an explicit spelling of the default and conflicts with `--show-tests`. The checkbox remains the one-click toggle.

The report excludes hidden tests from brief counts, coverage brief counts, triage, graph, details, Find options and matching, and overview symbol totals. The brief and status report the hidden test symbol delta count and the largest hidden max-side share. When a test-only diff is empty because tests are hidden, the empty state offers a `Show tests` action. The classification is deliberately conservative. Harness or benchmark modules under other directory names, such as `src/bench/` or `src/regression/`, may remain visible, so hiding tests does not remove all non-production code.

## Report reference

The report is one self-contained offline HTML file with inline CSS, JavaScript, and data. It has no external assets. The header shows the embedded Boreen logo and a link to the GitHub repository.

### Layout

At 1100 px wide and above, the report uses three regions. A collapsible left review rail capped at 300 px holds Files worth opening, the brief, and triage. The central graph takes the remaining height. A right inspector docked at 340 px has a collapse control. The toolbar `Review` and `Details` buttons collapse the rail and inspector.

Below 1100 px the layout stacks or collapses without horizontal scroll, the header wraps, and the rail and inspector start collapsed. Version and long provenance move from the header into overview metadata. The header keeps a compact sample-count chip and view controls.

### Files worth opening

The review rail opens with the Files worth opening section, collapsible with the ▾ toggle:

- The top two or three files from observed symbol deltas. Each shows its shift count and summed absolute share move. Clicking a file selects and promotes the strongest symbol shift in that file. Boreen skips synthetic stdlib files.
- A `Show only these files` shortcut filters the graph to symbol-layer nodes in those files and edges whose endpoints are both in those files. It switches to the symbol layer when needed and clears focus, selection, and promotions. The shortcut reads `Clear file filter` while the filter matches the listed files.
- An active file filter shows a header chip with a clear control and a `File filter` entry in the hidden-delta ledger with a `Clear file filter` action. The filter clears on Reset filters, layer switches, or Escape. Selecting an item outside the filtered files also clears it.

### 30-second PR brief

The review rail holds the brief, collapsible with the ▾ toggle:

- A runtime topology sentence for the symbol layer. It names material symbol shifts by change kind, newly hot and removed material edges, and active filters.
- A `Hidden from view` ledger with one entry per active reason that hides symbol-layer deltas. Each entry gives distinct hidden node and edge counts, the largest hidden max-side share when known, and a reveal action. Reasons are the coverage filter, hidden tests, node and edge change kinds, materiality residue, and build-time low-support gating. The brief ledger uses the same symbol-layer basis as its own counts. It leaves focus, file filter, Top nodes, and Min edge weight to the status bar. Low-support entries say to rebuild `boreen diff` with a lower `--min-share`. They also note that the report's Min share filter cannot restore those deltas. The hidden-test entry keeps the node-only hidden test count and largest share, and reports touching edges separately.
- The top three normalized share moves, with raw deltas and approximate 95% sampling bounds when applicable.
- Coverage covered and total lines plus uncovered and partial symbol counts when coverage is present. Hidden tests are excluded.

The status bar reports the current layer's visible and context delta counts and a compact summary of the same hidden-delta ledger for the active layer and all active filters.

### Triage tables

The rail also holds the triage tables, collapsible with the ▾ toggle:

- Top material symbol shifts ranked by normalized share move, with sampling interval bounds where applicable. Click a row to promote and highlight it in the graph.
- Newly hot material edges ranked by target share. A click promotes the edge, selects the source, and highlights the edge. The section shows a count of folded edge deltas.

### Graph

- Only applicable layers appear in the selector. The default is the coarsest applicable layer.
- Boreen uses execution-order ranks when at least half of the visible non-residual nodes have an incoming drawn edge. Otherwise it groups nodes by layer group (container for symbol and component layers, system for container and system layers) and orders them by change volume.
- Every column holds at most six boxes. The stream fills a column top to bottom, wraps to the next column, and adds a gap at group boundaries. Rank mode wraps each rank into its own columns.
- Pan and zoom use cursor-centered wheel zoom, with 1:1 scale on load. Controls include **Fit view**, reset view, focus chips, and drill-down to the next applicable layer.
- Context endpoint nodes appear when a changed edge touches a node that is not a delta at that layer. Context and residual cards show identity and status, or group, suppressed counts, and summed share, without weight, share, or sampling-interval rows.
- Node primary labels use a deterministic reader-facing phrase derived from the symbol name and owning scope instead of the raw qualified identifier. Normalization removes namespace and module prefixes, closure and impl noise, Rust hash suffixes, generic argument lists, and visibility markers. It splits snake_case, dotted, and camelCase names into words, keeps acronyms such as `HTTP`, and translates known operators such as `operator<<` to `Left shift`. When the phrase is empty, the label falls back to the raw label. Examples include `HubTelemetryCollector::collect` as `Collect`, `OrderService::create_order` as `Create order`, and `OrderService::create_order::{{closure}}` as `Create order closure`. Aggregate layers keep their hierarchy labels. Context endpoint nodes use the reader label for their symbol when one exists.
- Boreen computes reader labels before truncation and keeps them unique across all non-residual nodes in the layer model, so filtering visibility does not rename survivors. Same-name symbols resolve in a fixed order: owning scope (`Create order · OrderService`), source file stem, source stem with line, then raw id. The resolver applies the qualifier to the whole colliding set and escalates until each member is unique.
- The full raw qualified name, hierarchy path, source `file:line`, and change kind stay available in the identity card, inspector, accessible names, triage rows, Find, and JSON. Only the graph box primary text uses the reader label.
- Node primary labels use monospace text and middle truncation over the complete display text including the change glyph. A trailing `::segment` or ` · qualifier` stays whole when it fits within 60% of the character budget. The label reserves space for the coverage pill. Symbol sub-lines show only a middle-truncated `file:line`. A stdlib symbol node shows `N std symbols` (singular `1 std symbol`) instead of its synthetic file. Aggregate sub-lines show `+a -r ~c symbols`.
- Each real node box shows its risk score on a dedicated line. Residual and context nodes show no risk score. Structural stdlib nodes (symbol, component, container, and all-stdlib system nodes) show no risk score and no coverage pill; a system node mixing stdlib and project symbols stays non-structural and its risk counts project descendants only. Stdlib nodes are never hidden by Hide tests.
- Hovering or focusing a node or edge opens an HTML identity card clamped inside the graph pane. It shows the full identity, hierarchy path, source `file:line`, change kind, weight and share, sampling interval, risk when present, and coverage details. The report does not use native SVG `<title>` tooltips. The card has `role="tooltip"`, ignores pointer events, and clips inside a small pane.
- You can click and focus edges. `Enter` or `Space` selects and stops propagation so the SVG clear handler does not run. Nodes and edges keep full accessible names with identity, hierarchy path, source, weight and share, risk, and coverage. Escape hides a visible identity card first and keeps selection. A second Escape clears selection or focus.

### Filter bar

- **Hide tests/benches.** Checked by default (`defaults.hide_tests`) and a one-click toggle. It omits test and benchmark nodes and edges from brief, coverage brief counts, triage, graph, details, Find options and matching, and overview symbol totals. The hidden-test count covers symbol-layer test deltas after the coverage filter and ignores focus. The brief, triage note, and status report the largest excluded max-side share.
- **Uncovered/partial only.** Shown only when coverage data is present. It hides nodes and edges whose applicable-side coverage is `covered` or `unknown`, and keeps `uncovered` and `partial` items.
- **Find.** Jumps to a filtered symbol or file. Options and matching follow the shared filtered symbol set and update after Hide tests or coverage changes.
- Secondary controls live in a collapsed **Filters** disclosure. Its summary names the active materiality, for example `Filters · materiality ≥1%`:
  - **Min share %.** The default 1.0% applies to supported node and edge deltas using the larger of the base and target share. A node stays material when its own share meets the threshold or it is an endpoint of a material edge. Suppressed node and edge deltas fold into one dashed residual node per layer group. Selecting a residual lists its suppressed deltas. Choosing one promotes it into the graph. Promotion decrements residual counts. Promoted items survive threshold changes and row caps, but not Hide tests or coverage. `0` disables materiality and residuals. This report filter only affects supported deltas already classified into the model. It cannot restore ignored low-support deltas. Support gating at build time uses `--min-share` per side on observed symbol nodes and edges. It defaults to 1.0% and records factored low-support differences in `summary.ignored`. Rebuild `boreen diff` with a lower `--min-share` or `0` to include them; the report's Min share control cannot.
  - **Node change kinds and Edge change kinds.** Independent toggles for `Added`, `Changed`, and `Removed` nodes and `Added` and `Removed` edges. Every kind starts enabled. Node and edge filtering is independent. Hiding a node kind does not hide an allowed edge, and endpoints of visible edges appear as context nodes when their node delta is hidden. Disabling a kind hides matching deltas even when promoted, and re-enabling restores the promotion. The settings persist across layer switches and drill-down. Each hidden kind gets its own ledger entry. Edges currently classify only as added or removed, so no changed-edge toggle is shown.
  - **Top nodes.** At the symbol layer this defaults to 40 by normalized share delta and incident weight. `All` shows everything. Endpoints of drawn material edges, promoted items, the selected node, and residual nodes stay past the cap. The cap drops edges only when both endpoints are material nodes excluded by the cap. An enabled edge whose endpoints are hidden by node-kind filters stays visible with context endpoints.
  - **Min edge weight.** Hides material edges below a raw weight threshold. It runs before Top nodes and affects the incident weight used for ranking.
- **Reset filters** restores every model-defaulted control. Hide tests/benches returns to `defaults.hide_tests`. Material only returns to `defaults.materiality_pct > 0`. Min share returns to `defaults.materiality_pct`. Coverage filter is off, Min edge weight is 0, focus and the file filter are clear, Top nodes returns to 40 at the symbol layer or All otherwise, and every node and edge change kind returns to enabled. It clears promotions, selection, and view state. When tests are hidden and explain an empty graph, the empty state also offers a `Show tests` action.

### Inspector

The right inspector is docked at 340 px above 1100 px and collapses with `Details`:

- Residual nodes show their folded node and edge count in the label and a sub-line such as `Σ 4.25% · nodes +1 −0 ~1 · edges +1 −0`. Their inspector shows group, suppressed counts, summed share, change mixes, and promotable lists of every suppressed node and edge with a change badge, share, and source location when present. They show no weight, share, or sampling-interval rows.
- Context endpoints show identity, status, hierarchy path, source, and incident-edge details. They show no weight, share, or sampling-interval rows.
- Symbol nodes show full qualified identity, status, signature, hierarchy path, source `file:line`, weight and share, sampling interval, base and target coverage status with covered and total lines, and a `Risk` row when present. Long identifiers wrap with no ellipsis.
- Stdlib nodes show identity, status, hierarchy path, a `Stdlib` label, the `Collapsed std symbols` count when members exist on a symbol node, weight and share, and sampling interval. They omit kind, signature, source, coverage, and risk. Selecting a stdlib symbol node also renders `Collapsed std symbols (N)` with each member's qualified name, `file:line`, and weight summary for the top 25 members, followed by `N more` when the list is longer. Structural stdlib component nodes carry their library label; the container and an all-stdlib system node carry the generic `Standard library` label. They have no member list.
- Selected edges show both full endpoint identities, both hierarchy paths, both source locations when known, weight and share, sampling interval, endpoint-derived coverage with from and to statuses and covered and total lines, and suppression as a separate badge. Suppression and coverage are never concatenated.
- Component, container, and system nodes list descendant symbol deltas sorted by share move.
- Incident edges are accessible buttons that focus a material edge or promote a suppressed edge. Incident and residual lists keep suppression and coverage as separate elements.

### Overview and provenance

Summary totals stay visible. They cover base and target stacks, samples, frames, symbols, edges, coverage totals, filtered symbol delta counts with the hidden test count reported separately, and applicable layers. When stdlib symbols exist, a `Stdlib` line reports base and target member counts, distinct library counts, and collapsed graph symbol and edge counts.

Inputs, adapter format and ctags-used rows, capture notes, coverage input and summary rows, version, legend, and caveats live in a collapsed `Provenance & metadata` disclosure that is closed by default. The legend includes coverage status and edge marker entries when coverage is present. The provenance caveat notes that standard library functions collapse per library into one synthetic symbol before aggregation.

The sampling caveat states that approximate 95% intervals apply only to count-like symbol-layer weights and assume independent samples. It notes that correlated stack autocorrelation can make the intervals too narrow, that timed or arbitrary weights are excluded, and that the intervals are not run-to-run stability.

### Coverage display

When coverage data is present, nodes get a compact top-right coverage pill with a percentage or `?`. Full covered and total lines and percentages appear in the identity card and inspector. Residual nodes and stdlib nodes show no coverage pill. Structural stdlib nodes get no node coverage, and edges touching a structural stdlib node at the symbol, component, or container layer get no edge coverage; coverage mapping and rollups use the collapsed symbol index. Enabling **Uncovered/partial only** applies coverage status colors to pills and legend entries. Otherwise those colors stay muted so diff colors remain dominant.

Drawn edge labels show only the applicable-side weight with an explicit unit and no coverage percentage. Count-like captures such as folded, cpuprofile, and jfr-json, or captures with no recorded adapter format, use `samples`. Timed or arbitrary captures such as speedscope, pprof, and perf-script use `weight`. Edge coverage renders as a separate marker (`cov ✓`, `cov ◐`, `cov ✗`, or `cov ?`) with no percentage. The card and inspector show endpoint-derived statuses with covered and total line counts. The report has no graph legend overlay. The legend lives in overview metadata. When no coverage report is supplied, the report omits all coverage fields, indicators, legend entries, and filter controls.

### Sampling intervals

Sampling intervals use Wilson per-side 95% score intervals combined with the Newcombe difference method. Numeric intervals appear only for symbol-layer node and edge real deltas when both captures use count-like weights. Aggregate layers, context and residual nodes, and timed or arbitrary weight captures show `sampling interval not applicable`. Missing or zero totals show `sampling interval unavailable`. Bounds such as `+1.98 pp (95% approx. +1.86 to +2.10)` include a `within sampling noise` note when they span zero. The intervals are approximate and are not a run-to-run stability estimate.

### Serialized model

The report embeds the model as `<script type="application/json" id="boreen-profile-diff">` with `schema_version: 1`. The payload is escaped to prevent `</script>` injection. Identical inputs produce byte-identical HTML and JSON. `--json` emits the same model for downstream tools.

Summary observed counts (`base_symbols`, `target_symbols`, `base_edges`, `target_edges`, frames, resolved frames, sample totals, and ctags symbol counts) cover the full observed raw graphs. Symbol delta counts cover the supported collapsed topology. When support gating factors out low-support symbol differences, `summary.ignored` carries `symbol_nodes_added`, `symbol_nodes_removed`, `symbol_nodes_changed`, `symbol_edges_added`, and `symbol_edges_removed`. The field is omitted when all counts are zero.

Stdlib collapse adds optional fields to the same `schema_version: 1` model. `summary.stdlib` is present when either side has stdlib symbols and carries `base_members`, `target_members`, `base_libraries`, `target_libraries`, `base_collapsed_symbols`, `target_collapsed_symbols`, `base_collapsed_edges`, and `target_collapsed_edges`. Member counts are raw std graph nodes, library counts are distinct std libraries, and collapsed counts are the collapsed graph node and edge totals. `NodeDelta.stdlib` carries `key`, `label`, and optional `members` (`qualified_name`, `file`, `line`, `weight_base`, `weight_target`); members are attached only to stdlib symbol-layer nodes. `NodeDelta.risk` is optional and omitted for structural stdlib nodes, while non-std nodes keep the same risk object shape. Stdlib classification is Rust-only for now.
