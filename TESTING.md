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
sh scripts/test-profile-report.sh
```

`scripts/test-install.sh` exercises the installer against a local loopback server with stub archives. It covers all four targets, latest and pinned versions, custom install directories, `PATH` hints, temporary directory cleanup, checksum failures, missing downloaders, and unsupported platforms. Run `dash scripts/test-install.sh` where `dash` is available to check POSIX shell compatibility.

`scripts/test-profile-report.sh` extracts the `Resolve PR identity and captured SHAs` step from `.github/workflows/profile-report.yml` and runs it against stub `gh` responses. It covers same-repo payloads, fork lookups, mismatched merge parents, and invalid head SHAs.

The CI workflow runs `cargo test --workspace`, ShellCheck, `sh scripts/test-install.sh`, and `sh scripts/test-profile-report.sh`. ShellCheck covers `scripts/build-profile-report.sh` through `scripts/*.sh`.

## Verify profile capture and report

Capture a profile with release debug info and unstripped symbols:

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 CARGO_PROFILE_RELEASE_STRIP=none \
  cargo run -p boreen --release --example profile_examples -- /tmp/boreen-profile.pprof
```

The harness loops the four example report builds with the same inputs and flags as `scripts/build-pages.sh`. It prints sample count and elapsed time, writes a gzip pprof file, and parses the file with Boreen's pprof adapter. It exits non-zero and writes no file when the capture has fewer than 500 samples or no frame whose file contains `crates/boreen/src/`.

Build a report from two relative profile paths at the repository root:

```sh
cargo build -p boreen --release
sh scripts/build-profile-report.sh examples/pprof/base.pprof examples/pprof/target.pprof boreen-report \
  "base capture" "target capture"
```

`BOREEN_BIN` overrides the default `target/release/boreen`. The script rejects absolute or `..` profile paths, enforces a 180-second time limit and a 50 MiB cap per file, and deletes partial outputs on failure. Verify the HTML and JSON exist and contain no host paths:

```sh
ls -l boreen-report/boreen-pr-report.html boreen-report/boreen-pr-report.json
grep -F -e /home/ -e /Users/ -e "$PWD" \
  boreen-report/boreen-pr-report.html boreen-report/boreen-pr-report.json
```

The `grep` command must exit non-zero with no matches. Passing a forbidden string such as `/Users/` in either provenance argument must fail and remove the output files.

In GitHub Actions, the `Profile` workflow uploads `profile-main` on `main` pushes and main dispatches, and `profile-pr` on pull requests targeting `main`. Both artifacts contain `profile.pprof` with 90-day retention. A failed capture uploads nothing. A newer pull request capture cancels the superseded run for that pull request. Main pushes and dispatches each get their own concurrency group, so they do not cancel or wait on each other.

`Profile Report` resolves same-repo pull requests from `pull_requests[0]`. For fork pull requests without it, the job looks up the open PR by head repository and branch. It accepts 40- or 64-character lowercase commit SHAs. The captured head is `workflow_run.head_commit.id` or `workflow_run.head_sha`. The base SHA comes from `pull_requests[0].base.sha` when present, otherwise from the resolved PR's `base.sha`. The job sets the merge SHA only when the PR's `merge_commit_sha` has exactly the base and captured head as parents. Otherwise it leaves the merge SHA empty, so a moved base does not produce a stale merge SHA. The context job skips cancelled captures, closed PRs, and PRs that do not target `main` without commenting. A moved PR head records `stale=true` and updates the comment to an unavailable status.

The report waits up to 5 minutes for a queued or in-progress matching main baseline run. It fails with the base SHA when a matching run failed, when no run appears after the 30-second grace, or when no unexpired `profile-main` artifact exists. Profiles stage under `.boreen/`. Reports write under `boreen-report/` and upload as `boreen-report-pr-<number>` with 90-day retention.

The comment job creates or edits one `<!-- boreen-profile-report -->` comment. On success it links the report run and names the artifact and SHAs. On capture failure, stale head, skipped report, or report failure, it updates the same comment to an unavailable status naming the captured and current head SHAs and linking the trusted run. Success and provenance text state that the reports compare single sampled captures and are approximate. Dispatch `Profile` on `main` to seed a baseline for the current commit.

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
