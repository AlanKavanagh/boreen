# Testing Boreen

## Run the test suite

```sh
cargo test --workspace
```

The diagram JavaScript tests require Node on `PATH`. The Rust test runner invokes `node --test` on `crates/boreen/tests/js/` and fails with a message naming the missing binary.

## Test suites

| Location | Coverage |
| --- | --- |
| `crates/boreen/src/**` | Module unit tests for parsing, adapters, resolution, hierarchy, coverage, risk scores, escaping, and deterministic HTML |
| `crates/boreen/tests/cli.rs` | CLI pipeline, explicit and auto-generated ctags, mixed adapters, provenance fields, coverage flags, output paths, filter defaults, malformed inputs, and rejected legacy commands |
| `crates/boreen/tests/examples.rs` | Fixture pipeline for folded, speedscope, pprof, and JFR JSON, expected model signals, deterministic output, and corpus hygiene |
| `crates/boreen/tests/js_view.rs` | Runs the Node suite in `crates/boreen/tests/js/` |
| `crates/boreen/tests/js/*.test.js` | Diagram partition, hidden-test accounting, filter state, layout, viewport math, risk labels, text fitting, metrics, and sampling confidence |
| `crates/boreen/tests/examples_view.js` | Renders fixture models through the diagram view logic for the example assertions |
| `crates/boreen/benches/pipeline.rs` | Criterion benchmarks for parsing, ctags and coverage inputs, resolution, model building, rendering, and the full pipeline |

Run one Rust test binary or filter:

```sh
cargo test -p boreen --test cli
cargo test -p boreen risk_formula
```

Run one JavaScript test file directly:

```sh
node --test crates/boreen/tests/js/layout.test.js
```

## Run benchmarks

```sh
cargo bench -p boreen
```

Run every benchmark once without measuring:

```sh
cargo bench -p boreen -- --test
```

Criterion writes the HTML report to `target/criterion/report/index.html`.

The `Bench` workflow runs on pushes to `main` and on manual dispatch. It restores `criterion-main` from the latest successful run on `main`, then runs `cargo bench -p boreen --bench pipeline -- --save-baseline main` against that baseline. On `main`, it uploads `criterion-main` with 90-day retention. Every successful run uploads `criterion-report` with 30-day retention. Pull requests compile the benchmarks in the `CI` workflow and do not run them. Treat the comparison as a trend because GitHub-hosted runner performance varies between runs.

## Check scripts and installer

```sh
shellcheck -s sh install.sh scripts/*.sh
sh scripts/test-install.sh
```

`scripts/test-install.sh` exercises the installer against a local loopback server with stub archives. It covers all four targets, latest and pinned versions, custom install directories, `PATH` hints, temporary directory cleanup, checksum failures, missing downloaders, and unsupported platforms. Run `dash scripts/test-install.sh` where `dash` is available to check POSIX shell compatibility.

The CI workflow runs `cargo test --workspace`, ShellCheck, and `sh scripts/test-install.sh`.

## Regenerate example fixtures

The committed pprof fixtures come from a deterministic generator:

```sh
cargo run -p boreen --example generate_pprof_fixtures
```

The generator accepts an optional output directory. Regenerating into a temporary directory must produce byte-identical files:

```sh
cargo run -p boreen --example generate_pprof_fixtures -- /tmp/boreen-examples/pprof
cmp examples/pprof/base.pprof /tmp/boreen-examples/pprof/base.pprof
cmp examples/pprof/target.pprof /tmp/boreen-examples/pprof/target.pprof
```
