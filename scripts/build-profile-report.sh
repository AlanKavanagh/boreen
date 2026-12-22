#!/bin/sh
set -eu

TIME_LIMIT_SECONDS=180
MAX_OUTPUT_BYTES=52428800
HTML_NAME=boreen-pr-report.html
JSON_NAME=boreen-pr-report.json

fail() {
  printf 'build-profile-report: error: %s\n' "$*" >&2
  exit 1
}

run_with_timeout() {
  limit=$1
  shift
  if command -v timeout >/dev/null 2>&1; then
    timeout "$limit" "$@"
    return $?
  fi
  if command -v gtimeout >/dev/null 2>&1; then
    gtimeout "$limit" "$@"
    return $?
  fi
  "$@" &
  cmd_pid=$!
  # macOS lacks GNU timeout; supervise the child with a kill timer.
  (
    sleep "$limit"
    kill -TERM "$cmd_pid" 2>/dev/null || exit 0
    sleep 2
    kill -KILL "$cmd_pid" 2>/dev/null || exit 0
  ) &
  watcher_pid=$!
  if wait "$cmd_pid"; then
    status=0
  else
    status=$?
  fi
  kill "$watcher_pid" 2>/dev/null || true
  wait "$watcher_pid" 2>/dev/null || true
  return "$status"
}

check_relative_path() {
  label=$1
  value=$2
  case "$value" in
    "") fail "$label path must not be empty" ;;
    /*) fail "$label path must be relative to the repository root: $value" ;;
  esac
  case "/$value/" in
    */../*) fail "$label path must not contain '..'" ;;
  esac
}

check_report_file() {
  label=$1
  path=$2
  [ -f "$path" ] || fail "missing report $label: $path"
  [ -s "$path" ] || fail "empty report $label: $path"
  bytes=$(wc -c < "$path" | tr -d '[:space:]')
  [ "$bytes" -le "$MAX_OUTPUT_BYTES" ] ||
    fail "report $label is $bytes bytes; limit is $MAX_OUTPUT_BYTES"
  for needle in '/home/' '/Users/' "$invocation_cwd" "$repo_root"; do
    if [ -z "$needle" ] || [ "$needle" = "/" ]; then
      continue
    fi
    if grep -Fq -- "$needle" "$path"; then
      fail "report $label contains forbidden host path '$needle'"
    fi
  done
}

main() {
  [ "$#" -eq 5 ] ||
    fail "usage: $0 <base.pprof> <target.pprof> <output-dir> <base-capture-text> <target-capture-text>"

  base_arg=$1
  target_arg=$2
  out_arg=$3
  base_text=$4
  target_text=$5
  invocation_cwd=$(pwd -P)
  script_dir=$(unset CDPATH; cd -- "$(dirname -- "$0")" && pwd)
  repo_root=$(unset CDPATH; cd -- "$script_dir/.." && pwd)

  check_relative_path "base profile" "$base_arg"
  check_relative_path "target profile" "$target_arg"
  [ -n "$out_arg" ] || fail "output directory must not be empty"
  case "/$out_arg/" in
    */../*) fail "output directory must not contain '..'" ;;
  esac
  case "$out_arg" in
    /*) out_abs=$out_arg ;;
    *) out_abs="$repo_root/$out_arg" ;;
  esac
  case "$out_abs" in
    "/" | "$repo_root" | "$repo_root/") fail "refusing output directory '$out_arg'" ;;
  esac
  if [ -e "$out_abs" ] && [ ! -d "$out_abs" ]; then
    fail "output path exists and is not a directory: $out_arg"
  fi

  boreen_bin=${BOREEN_BIN:-target/release/boreen}
  case "$boreen_bin" in
    /*) ;;
    *) boreen_bin="$repo_root/$boreen_bin" ;;
  esac
  [ -x "$boreen_bin" ] || fail "boreen binary is not executable: $boreen_bin"

  mkdir -p "$out_abs"
  html_path="$out_abs/$HTML_NAME"
  json_path="$out_abs/$JSON_NAME"
  cleanup_partial() {
    rm -f "$html_path" "$json_path"
  }
  trap cleanup_partial 0
  rm -f "$html_path" "$json_path"

  cd "$repo_root"
  if ! run_with_timeout "$TIME_LIMIT_SECONDS" "$boreen_bin" diff \
    "$base_arg" "$target_arg" \
    --repo . \
    --system-name boreen \
    --base-capture "$base_text" \
    --target-capture "$target_text" \
    --html "$out_arg/$HTML_NAME" \
    --json "$out_arg/$JSON_NAME"; then
    fail "boreen diff failed or exceeded ${TIME_LIMIT_SECONDS}s time limit"
  fi

  check_report_file "HTML" "$html_path"
  check_report_file "JSON" "$json_path"
  trap - 0
  printf 'Built profile report at %s\n' "$out_abs"
}

main "$@"
