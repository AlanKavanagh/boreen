# Developing Boreen

## Prerequisites

- Rust stable and Cargo.
- Node 20 or later on `PATH` for the diagram JavaScript tests. See [TESTING.md](TESTING.md).
- Universal Ctags to resolve folded and `perf-script` captures or to auto-generate ctags. On macOS, run `brew install universal-ctags`. Boreen does not accept `/usr/bin/ctags`, which is BSD ctags.
- POSIX `sh`, `curl` or `wget`, and ShellCheck for the scripts.

## Build from source

```sh
cargo build -p boreen --release
```

The binary is `target/release/boreen`. To run it from the workspace:

```sh
cargo run -p boreen -- --help
```

## Project layout

- `crates/boreen/src/main.rs` holds the CLI and output writing.
- `crates/boreen/src/pipeline.rs` holds the shared diff pipeline behind the CLI and example profiler harness.
- `crates/boreen/src/adapters/` parses the folded, pprof, cpuprofile, speedscope, perf-script, and jfr-json inputs.
- `crates/boreen/src/resolve.rs`, `layers.rs`, and `profile_diff.rs` resolve frames, build the C4-inspired hierarchy, and produce the diff model.
- `crates/boreen/src/ctags_input.rs`, `coverage_input.rs`, and `tool_input.rs` handle ctags JSON, LCOV coverage, and ctags generation.
- `crates/boreen/src/diagram/` holds the HTML template, CSS, and JavaScript report assets.
- `crates/boreen/examples/generate_pprof_fixtures.rs` generates the committed pprof fixtures.
- `crates/boreen/examples/profile_examples.rs` captures a CPU profile of the four example report builds.
- `examples/` holds the synthetic fixture sets. `scripts/` holds the Pages builder, profile report builder, and installer test script.
- `.github/workflows/` holds the CI, release, Pages, benchmark, profile capture, and profile report workflows.

## Scripts

| Script | Purpose |
| --- | --- |
| `install.sh` | POSIX installer used by the README one-liners |
| `scripts/build-pages.sh <out-dir> [binary]` | Builds the example site from the fixtures. The binary defaults to `target/release/boreen` |
| `scripts/build-profile-report.sh <base.pprof> <target.pprof> <output-dir> <base-capture-text> <target-capture-text>` | Builds a profile report under a time limit and output caps. Reads `BOREEN_BIN` or defaults to `target/release/boreen` |
| `scripts/test-install.sh` | Exercises `install.sh` against a local stub release server |

Build the example site locally into the ignored `_site/` directory:

```sh
cargo build -p boreen --release
sh scripts/build-pages.sh _site target/release/boreen
```

The Pages workflow rebuilds this site on every push to `main`. The script rejects unsafe output directories. For destinations inside the repository, it allows only `_site/`.

## Profile capture and reports

Capture a local profile of the four example report builds with debug info and symbols:

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 CARGO_PROFILE_RELEASE_STRIP=none \
  cargo run -p boreen --release --example profile_examples -- profile.pprof
```

The harness runs the folded plus ctags plus coverage, speedscope, pprof plus coverage, and JFR JSON examples with the same inputs and flags as `scripts/build-pages.sh`, including `--system-name acme`. It samples at 1000 Hz for a fixed 2000 iterations, writes a gzip pprof capture, then parses it with Boreen's pprof adapter. It exits non-zero without writing the output file unless the capture has at least 500 samples and a frame from `crates/boreen/src/`.

Build a report from two relative profile paths at the repository root:

```sh
cargo build -p boreen --release
sh scripts/build-profile-report.sh examples/pprof/base.pprof examples/pprof/target.pprof boreen-report \
  "main baseline" "PR target"
```

The script runs `boreen diff` with `--repo .` and `--system-name boreen`, enforces a 180-second time limit and a 50 MiB limit per report file, and rejects reports containing `/home/`, `/Users/`, or the repository path. It writes `boreen-pr-report.html` and `boreen-pr-report.json` in the output directory. The ignored `boreen-report/` directory keeps reports out of hidden dot-paths, which `actions/upload-artifact` excludes by default.

The `Profile` workflow triggers on pushes to `main`, pull requests targeting `main` on opened, synchronize, and reopened events, and manual dispatch. It runs with `contents: read`, captures the default pull request merge ref, and uploads `profile-main` on `main` or dispatch and `profile-pr` on pull requests with 90-day retention. Pull request captures cancel superseded runs for the same pull request. Pushes and dispatches on `main` each use a unique concurrency group, so they never share a concurrency slot or cancel one another.

The `Profile Report` workflow triggers after a completed `Profile` run. Its read-only `context` job runs for pull request captures that succeeded or failed, and skips cancelled captures. It resolves `workflow_run.pull_requests[0].number` when present, otherwise looks up the open pull request from the captured head repository and branch, filtering for open pull requests targeting `main` that match the captured commit. It reads the captured commit and, when it has two parents, derives the captured base SHA from the first parent, the captured head SHA from the second parent, and the merge SHA from the captured commit. A single-parent captured commit keeps `workflow_run.head_commit.id` or the captured commit as the captured head and leaves the base SHA unset so the report job fails clearly instead of pairing a live moving base. The job checks that the pull request is open and targets `main`, sets `stale=true` when the current head differs from the captured head, and outputs validated scalars for downstream jobs.

The `report` job runs only when the context `proceed` is `true`, `stale` is not `true`, and the triggering capture succeeded, with `contents: read`, `actions: read`, and `pull-requests: read`. It never checks out PR code. It looks for an unexpired `profile-main` artifact from a successful `Profile` run on `main` at the exact captured base SHA with event `push` or `workflow_dispatch`. If a matching main run is queued, in progress, or waiting, the job polls for up to 5 minutes. A matching completed run that failed, a missing artifact, or no matching run after a 30-second grace fails clearly naming the base SHA. Download archives must contain one regular `profile.pprof` within the compressed and uncompressed size caps. Profiles stage under `.boreen/`, the report is written to the non-hidden `boreen-report/` directory, and the job uploads `boreen-report-pr-<number>` with 90-day retention.

The `comment` job runs with `needs: [context, report]` and only `pull-requests: write`, consumes no artifact content, and finds or creates one bot-owned `<!-- boreen-profile-report -->` comment per PR. On success it links the `Profile Report` run and names the artifact, PR number, and captured head SHA. When the capture failed, the head moved, the report was skipped, or the report failed, it updates the same marker comment to an unavailable status naming the captured and current head SHAs and linking the trusted run, so an old report link no longer looks current. Fork pull requests use the same context resolution. The comment states that the report compares single sampled captures from separate runner runs and is approximate.

To seed a missing baseline for the current `main` commit, run `Profile` with `workflow_dispatch` on `main`. Reports compare single sampled captures from separate GitHub-hosted runner runs, so results are approximate and are a map for scrutiny, not a regression gate. The Pages site is unchanged.

## Releases

Bump `version` in `crates/boreen/Cargo.toml` to publish a new release. Pushes to `main` run `Release`, which publishes `v<version>` when that tag does not exist. The workflow builds four Unix archives for Linux and macOS on x86_64 and arm64, writes `sha256sums.txt`, and leaves existing tags untouched.

`install.sh` downloads the matching archive for the host platform, verifies its SHA-256 checksum, and installs `boreen` into `~/.local/bin` by default.

## Tests

Run `cargo test --workspace`. See [TESTING.md](TESTING.md) for the test suites, script checks, and fixture regeneration.
