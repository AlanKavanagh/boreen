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

The harness runs the four examples with the same inputs and flags as `scripts/build-pages.sh`: folded with ctags and coverage, speedscope, pprof with coverage, and JFR JSON. It uses `--system-name acme`, samples at 1000 Hz for 2000 iterations, writes a gzip pprof file, and parses the file with Boreen's pprof adapter. It exits non-zero without writing the output file unless the capture has at least 500 samples and a frame from `crates/boreen/src/`.

Build a report from two relative profile paths at the repository root:

```sh
cargo build -p boreen --release
sh scripts/build-profile-report.sh examples/pprof/base.pprof examples/pprof/target.pprof boreen-report \
  "main baseline" "PR target"
```

The script runs `boreen diff` with `--repo .` and `--system-name boreen`, enforces a 180-second time limit and a 50 MiB limit per report file, and rejects reports containing `/home/`, `/Users/`, or the repository path. It writes `boreen-pr-report.html` and `boreen-pr-report.json` in the output directory. The ignored `boreen-report/` directory keeps report paths out of hidden directories because `actions/upload-artifact` excludes hidden paths by default.

The `Profile` workflow triggers on pushes to `main`, pull requests targeting `main` on opened, synchronize, and reopened events, and manual dispatch. It runs with `contents: read` and captures the default pull request merge ref. Main pushes and dispatches upload `profile-main`. Pull requests upload `profile-pr`. Both artifacts keep 90-day retention. Pull request captures cancel superseded runs for the same pull request. Main pushes and dispatches each use a unique concurrency group, so they do not share a slot or cancel each other.

The `Profile Report` workflow triggers after a completed `Profile` run. Its read-only `context` job handles pull request captures that succeeded or failed and skips cancelled captures. It reads `workflow_run.pull_requests[0].number` when present. Otherwise it looks up the open pull request by head repository and branch, filtering for PRs targeting `main` that match the captured commit. For `pull_request` runs, `workflow_run.head_sha` is the PR head commit. The job uses `workflow_run.head_commit.id` or that SHA as the captured head. It reads the base SHA from `workflow_run.pull_requests[0].base.sha` when present, otherwise from the resolved PR's `base.sha`. Commit SHAs may be 40 or 64 lowercase hex characters for SHA-1 and SHA-256 repositories. The job sets `merge-sha` only when the PR's `merge_commit_sha` names a commit whose parents are exactly the base SHA and captured head SHA. A merge commit built for a moved base leaves `merge-sha` empty. The context job checks that the PR is open and targets `main`, sets `stale=true` when the current head differs from the captured head, and outputs validated values.

The `report` job runs only when `proceed` is `true`, `stale` is not `true`, and the capture succeeded. It has `contents: read`, `actions: read`, and `pull-requests: read`, and it never checks out PR code. It looks for an unexpired `profile-main` artifact from a successful `Profile` run on `main` at the exact captured base SHA, from a `push` or `workflow_dispatch` event. If a matching run is queued, in progress, or waiting, the job polls for up to 5 minutes. It fails with the base SHA when a matching run failed, when no artifact exists, or when no run appears after 30 seconds. Download archives must contain one regular `profile.pprof` within the compressed and uncompressed size caps. Profiles stage under `.boreen/`. The job writes the report to `boreen-report/` and uploads `boreen-report-pr-<number>` with 90-day retention.

The `comment` job declares `needs: [context, report]`, has only `pull-requests: write`, and consumes no artifact content. It finds or creates one bot-owned `<!-- boreen-profile-report -->` comment per PR. On success it links the `Profile Report` run and names the artifact, PR number, and captured head SHA. When the capture failed, the head moved, the report was skipped, or the report failed, it updates the same marker comment to an unavailable status. That status names the captured and current head SHAs and links the trusted run so an old report link no longer looks current. Fork pull requests use the same context resolution. The comment states that the report compares single sampled captures from separate runner runs and is approximate.

To seed a missing baseline for the current `main` commit, run `Profile` with `workflow_dispatch` on `main`. Reports compare single sampled captures from separate GitHub-hosted runner runs, so treat the results as an approximate guide for scrutiny, not a regression gate. The Pages site is unchanged.

## Releases

Bump `version` in `crates/boreen/Cargo.toml` to publish a new release. Pushes to `main` run `Release`, which publishes `v<version>` when that tag does not exist. The workflow builds four Unix archives for Linux and macOS on x86_64 and arm64, writes `sha256sums.txt`, and leaves existing tags untouched.

`install.sh` downloads the matching archive for the host platform, verifies its SHA-256 checksum, and installs `boreen` into `~/.local/bin` by default.

## Tests

Run `cargo test --workspace`. See [TESTING.md](TESTING.md) for the test suites, script checks, and fixture regeneration.
