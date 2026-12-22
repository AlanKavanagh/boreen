#!/bin/sh
set -eu

cleanup() {
  if [ -n "$boreen_tmpdir" ] && [ -d "$boreen_tmpdir" ]; then
    rm -rf "$boreen_tmpdir"
  fi
  if [ -n "$boreen_install_tmp" ] && [ -e "$boreen_install_tmp" ]; then
    rm -f "$boreen_install_tmp"
  fi
}

fail() {
  printf 'boreen-install: error: %s\n' "$*" >&2
  exit 1
}

validate_base_url() {
  case "$1" in
    https://*) boreen_secure=1 ;;
    http://127.0.0.1:*|http://localhost:*) boreen_secure=0 ;;
    *) fail "BOREEN_RELEASE_BASE_URL must use https:// (http:// loopback is allowed for local tests)" ;;
  esac
}

detect_target() {
  case "$(uname -s)" in
    Linux) boreen_os=unknown-linux-musl ;;
    Darwin) boreen_os=apple-darwin ;;
    *) fail "unsupported operating system '$(uname -s)'; supported: Linux and macOS on x86_64 and arm64" ;;
  esac

  case "$(uname -m)" in
    x86_64|amd64) boreen_arch=x86_64 ;;
    aarch64|arm64) boreen_arch=aarch64 ;;
    *) fail "unsupported architecture '$(uname -m)'; supported: x86_64 and arm64 on Linux and macOS" ;;
  esac

  boreen_target="${boreen_arch}-${boreen_os}"
  boreen_asset="boreen-${boreen_target}.tar.gz"
}

select_downloader() {
  if command -v curl >/dev/null 2>&1; then
    boreen_downloader=curl
  elif command -v wget >/dev/null 2>&1; then
    boreen_downloader=wget
    boreen_wget_https_only=0
    if wget --help 2>&1 | grep -q -- '--https-only'; then
      boreen_wget_https_only=1
    fi
  else
    fail "neither curl nor wget is available on PATH"
  fi
}

download_file() {
  boreen_url=$1
  boreen_out=$2

  if [ "$boreen_downloader" = curl ]; then
    if [ "$boreen_secure" = 1 ]; then
      curl --proto '=https' --proto-redir '=https' -fsSL "$boreen_url" -o "$boreen_out" || fail "failed to download $boreen_url"
    else
      curl -fsSL "$boreen_url" -o "$boreen_out" || fail "failed to download $boreen_url"
    fi
  else
    if [ "$boreen_secure" = 1 ] && [ "$boreen_wget_https_only" = 1 ]; then
      wget --https-only -q -O "$boreen_out" "$boreen_url" || fail "failed to download $boreen_url"
    else
      wget -q -O "$boreen_out" "$boreen_url" || fail "failed to download $boreen_url"
    fi
  fi
}

verify_checksum() {
  boreen_expected=$(awk -v asset="$boreen_asset" '$2 == asset { print $1; exit }' "$boreen_tmpdir/sha256sums.txt")
  [ -n "$boreen_expected" ] || fail "no checksum entry for $boreen_asset in sha256sums.txt"

  if command -v sha256sum >/dev/null 2>&1; then
    boreen_actual=$(sha256sum "$boreen_tmpdir/$boreen_asset" | awk '{ print $1 }')
  elif command -v shasum >/dev/null 2>&1; then
    boreen_actual=$(shasum -a 256 "$boreen_tmpdir/$boreen_asset" | awk '{ print $1 }')
  else
    fail "neither sha256sum nor shasum is available on PATH"
  fi

  [ "$boreen_actual" = "$boreen_expected" ] || fail "checksum mismatch for $boreen_asset"
}

install_binary() {
  tar -xzf "$boreen_tmpdir/$boreen_asset" -C "$boreen_tmpdir" || fail "failed to extract $boreen_asset"
  [ -f "$boreen_tmpdir/boreen" ] || fail "archive $boreen_asset does not contain boreen"

  mkdir -p "$boreen_install_dir" || fail "failed to create $boreen_install_dir"
  boreen_install_tmp="$boreen_install_dir/.boreen.tmp.$$"
  cp "$boreen_tmpdir/boreen" "$boreen_install_tmp" || fail "failed to copy boreen into $boreen_install_dir"
  chmod 0755 "$boreen_install_tmp" || fail "failed to mark boreen executable"
  mv -f "$boreen_install_tmp" "$boreen_install_dir/boreen" || fail "failed to install $boreen_install_dir/boreen"
  boreen_install_tmp=""
}

main() {
  boreen_tmpdir=""
  boreen_install_tmp=""
  trap cleanup 0
  trap 'exit 1' HUP INT TERM

  boreen_install_dir=${BOREEN_INSTALL_DIR:-"$HOME/.local/bin"}
  boreen_base=${BOREEN_RELEASE_BASE_URL:-"https://github.com/AlanKavanagh/boreen/releases"}
  boreen_base=${boreen_base%/}

  validate_base_url "$boreen_base"
  detect_target
  select_downloader

  if [ -n "${BOREEN_VERSION:-}" ]; then
    boreen_version=${BOREEN_VERSION#v}
    [ -n "$boreen_version" ] || fail "BOREEN_VERSION must not be empty"
    boreen_release_base="${boreen_base}/download/v${boreen_version}"
  else
    boreen_release_base="${boreen_base}/latest/download"
  fi

  boreen_tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/boreen-install.XXXXXX") || fail "failed to create temporary directory"
  download_file "${boreen_release_base}/sha256sums.txt" "$boreen_tmpdir/sha256sums.txt"
  download_file "${boreen_release_base}/${boreen_asset}" "$boreen_tmpdir/${boreen_asset}"
  verify_checksum
  install_binary

  printf 'Installed boreen to %s/boreen\n' "$boreen_install_dir"
  printf 'License: MIT, see https://github.com/AlanKavanagh/boreen/blob/main/LICENSE\n'

  case ":${PATH:-}:" in
    *":${boreen_install_dir}:"*) ;;
    *)
      printf "Add %s to your PATH:\n  export PATH=\"%s:\$PATH\"\n" "$boreen_install_dir" "$boreen_install_dir" >&2
      ;;
  esac
}

main "$@"
