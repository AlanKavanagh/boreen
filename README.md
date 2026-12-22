<p align="center">
  <img src="assets/boreen-logo.jpg" alt="Boreen logo: a winding stone-walled lane inside a circle" width="300">
</p>

# Boreen: runtime-observed execution diffs

[![CI](https://github.com/AlanKavanagh/boreen/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AlanKavanagh/boreen/actions/workflows/ci.yml)
[![Release](https://github.com/AlanKavanagh/boreen/actions/workflows/release.yml/badge.svg?branch=main)](https://github.com/AlanKavanagh/boreen/actions/workflows/release.yml)
[![Pages](https://github.com/AlanKavanagh/boreen/actions/workflows/pages.yml/badge.svg?branch=main)](https://github.com/AlanKavanagh/boreen/actions/workflows/pages.yml)
[![Latest release](https://img.shields.io/github/v/release/AlanKavanagh/boreen?display_name=tag)](https://github.com/AlanKavanagh/boreen/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Boreen is a standalone Unix profiling tool that produces execution diffs for AI-generated or unfamiliar pull requests. It is a rough map for large AI-generated PRs, showing where human scrutiny matters. Boreen compares two profile captures of the same system and groups runtime frames into a C4-inspired hierarchy. The report shows what changed in runtime topology, which normalized sample-share shifts are material, and which files to open first. The output is one self-contained offline HTML report plus the JSON model.

Boreen reads folded eBPF and perf stacks with Universal Ctags JSON, or standard profiler formats such as pprof, cpuprofile, speedscope, `perf script`, and JFR JSON. No git history is required when you pass ctags files. With `--repo` and optional git refs, Boreen runs Universal Ctags for you.

The name comes from Irish *bóithrín*, a diminutive of *bóthar* ("road") meaning a small lane or boreen. The anglicised spelling is *boreen*, and the logo shows one of these narrow stone-walled lanes.

## Install

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/AlanKavanagh/boreen/main/install.sh | sh
```

```sh
wget -qO- https://raw.githubusercontent.com/AlanKavanagh/boreen/main/install.sh | sh
```

The installer supports macOS and Linux on x86_64 and arm64. It downloads the matching binary from the latest GitHub Release, verifies its SHA-256 checksum, and installs `boreen` into `~/.local/bin`. The one-liner trusts the `install.sh` script on the `main` branch, so inspect or pin the script if you need a fixed copy.

Set `BOREEN_INSTALL_DIR` to install elsewhere and `BOREEN_VERSION` to pin a release. In a piped command, put the variable assignment on the `sh` side:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/AlanKavanagh/boreen/main/install.sh | BOREEN_VERSION=0.1.0 sh
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/AlanKavanagh/boreen/main/install.sh | BOREEN_INSTALL_DIR="$HOME/bin" sh
```

To build from source, see [DEVELOPING.md](DEVELOPING.md).

## Quick start

```sh
boreen diff examples/folded-ctags/base.folded examples/folded-ctags/target.folded \
  --base-ctags examples/folded-ctags/base.ctags.json \
  --target-ctags examples/folded-ctags/target.ctags.json \
  --base-coverage examples/folded-ctags/base.info \
  --target-coverage examples/folded-ctags/target.info \
  --system-name acme \
  --html /tmp/boreen-folded.html --json /tmp/boreen-folded.json
```

Open the HTML report offline.

## Examples

The `examples/` directory contains small synthetic fixture sets for four adapters. [examples/README.md](examples/README.md) lists every command and its expected signals. The Pages workflow publishes the rendered example reports to [GitHub Pages](https://alankavanagh.github.io/boreen/) on every push to `main`.

## Documentation

- [Reference](docs/reference.md) lists the CLI, input formats, coverage, hierarchy, report regions, and JSON model.
- [How Boreen compares profiles](docs/explanation.md) explains graph deltas, normalized shares, risk scores, and sampling uncertainty.
- [Developing](DEVELOPING.md) describes source builds, project layout, scripts, and releases.
- [Testing](TESTING.md) lists the test suites, script checks, and fixture regeneration.

## License

The [MIT License](LICENSE) covers Boreen.
