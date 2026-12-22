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

- `crates/boreen/src/main.rs` holds the CLI and diff pipeline.
- `crates/boreen/src/adapters/` parses the folded, pprof, cpuprofile, speedscope, perf-script, and jfr-json inputs.
- `crates/boreen/src/resolve.rs`, `layers.rs`, and `profile_diff.rs` resolve frames, build the C4-inspired hierarchy, and produce the diff model.
- `crates/boreen/src/ctags_input.rs`, `coverage_input.rs`, and `tool_input.rs` handle ctags JSON, LCOV coverage, and ctags generation.
- `crates/boreen/src/diagram/` holds the HTML template, CSS, and JavaScript report assets.
- `crates/boreen/examples/generate_pprof_fixtures.rs` generates the committed pprof fixtures.
- `examples/` holds the synthetic fixture sets. `scripts/` holds the Pages builder and installer test script.
- `.github/workflows/` holds the CI, release, and Pages workflows.

## Scripts

| Script | Purpose |
| --- | --- |
| `install.sh` | POSIX installer used by the README one-liners |
| `scripts/build-pages.sh <out-dir> [binary]` | Builds the example site from the fixtures. The binary defaults to `target/release/boreen` |
| `scripts/test-install.sh` | Exercises `install.sh` against a local stub release server |

Build the example site locally into the ignored `_site/` directory:

```sh
cargo build -p boreen --release
sh scripts/build-pages.sh _site target/release/boreen
```

The Pages workflow rebuilds this site on every push to `main`. The script rejects unsafe output directories. For destinations inside the repository, it allows only `_site/`.

## Releases

Bump `version` in `crates/boreen/Cargo.toml` to publish a new release. Pushes to `main` run `Release`, which publishes `v<version>` when that tag does not exist. The workflow builds four Unix archives for Linux and macOS on x86_64 and arm64, writes `sha256sums.txt`, and leaves existing tags untouched.

`install.sh` downloads the matching archive for the host platform, verifies its SHA-256 checksum, and installs `boreen` into `~/.local/bin` by default.

## Tests

Run `cargo test --workspace`. See [TESTING.md](TESTING.md) for the test suites, script checks, and fixture regeneration.
