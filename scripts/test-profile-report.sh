#!/bin/sh
set -eu

fail() {
  printf 'test-profile-report: failed: %s\n' "$*" >&2
  exit 1
}

pass() {
  printf 'ok - %s\n' "$*"
}

repo_root=$(unset CDPATH; cd -- "$(dirname -- "$0")/.." && pwd)
workflow="$repo_root/.github/workflows/profile-report.yml"
[ -f "$workflow" ] || fail "workflow not found: $workflow"

work_root=$(mktemp -d "${TMPDIR:-/tmp}/boreen-profile-report-test.XXXXXX")
cleanup() {
  rm -rf "$work_root"
}
trap cleanup 0
trap 'exit 1' HUP INT TERM

identity_script="$work_root/identity.sh"
awk '
  /^      - name: Resolve PR identity and captured SHAs$/ { in_step = 1; next }
  in_step && /^        run: [|]$/ { in_run = 1; next }
  in_run {
    if ($0 ~ /^          /) {
      print substr($0, 11)
      next
    }
    if ($0 ~ /^[[:space:]]*$/) {
      print ""
      next
    }
    exit
  }
' "$workflow" > "$identity_script"
grep -q 'is_sha()' "$identity_script" || fail "could not extract identity step script from $workflow"

mkdir -p "$work_root/bin"
cat > "$work_root/bin/gh" <<'EOF'
#!/bin/sh
set -eu
[ "${1:-}" = "api" ] || {
  printf 'gh stub: unsupported command: %s\n' "$*" >&2
  exit 1
}
shift
endpoint=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --paginate) shift ;;
    -X) shift 2 ;;
    -f) shift 2 ;;
    --jq) shift 2 ;;
    *) endpoint=$1; shift ;;
  esac
done
case "$endpoint" in
  */pulls)
    cat "$GH_STUB_DIR/pulls-list.json"
    ;;
  */pulls/*)
    cat "$GH_STUB_DIR/pull-${endpoint##*/}.json"
    ;;
  */git/commits/*)
    commit_sha=${endpoint##*/}
    commit_file="$GH_STUB_DIR/commit-$commit_sha.json"
    if [ ! -f "$commit_file" ]; then
      printf 'gh stub: unexpected commit %s\n' "$commit_sha" >&2
      exit 1
    fi
    cat "$commit_file"
    ;;
  *)
    printf 'gh stub: unexpected endpoint %s\n' "$endpoint" >&2
    exit 1
    ;;
esac
EOF
chmod 0755 "$work_root/bin/gh"

run_identity() {
  case_dir=$1
  : > "$case_dir/outputs.txt"
  status=0
  PATH="$work_root/bin:$PATH" \
    GH_TOKEN=test-token \
    REPO=octo/boreen \
    GH_STUB_DIR="$case_dir" \
    GITHUB_EVENT_PATH="$case_dir/event.json" \
    GITHUB_OUTPUT="$case_dir/outputs.txt" \
    sh "$identity_script" > "$case_dir/stdout.txt" 2> "$case_dir/stderr.txt" || status=$?
  printf '%s\n' "$status" > "$case_dir/status.txt"
}

output_value() {
  key=$1
  file=$2
  awk -v key="$key" 'index($0, key "=") == 1 { print substr($0, length(key) + 2); exit }' "$file"
}

assert_status() {
  name=$1
  case_dir=$2
  expected=$3
  actual=$(cat "$case_dir/status.txt")
  [ "$actual" = "$expected" ] || fail "$name: expected exit status $expected, got $actual: $(cat "$case_dir/stderr.txt")"
}

assert_output() {
  name=$1
  case_dir=$2
  key=$3
  expected=$4
  actual=$(output_value "$key" "$case_dir/outputs.txt")
  [ "$actual" = "$expected" ] || fail "$name: $key expected '$expected', got '$actual' (stderr: $(cat "$case_dir/stderr.txt"))"
}

assert_invalid_head() {
  name=$1
  case_dir=$2
  status=$(cat "$case_dir/status.txt")
  [ "$status" -ne 0 ] || fail "$name: expected nonzero exit, got 0"
  grep -q 'invalid head_sha' "$case_dir/stderr.txt" || fail "$name: missing invalid head_sha error: $(cat "$case_dir/stderr.txt")"
  pass "invalid head_sha rejected: $name"
}

BASE_SHA=a45f3eeaff494196635407021825e2fc0dbc035104c122d1e22ad868d68c26cb
HEAD_SHA=154a237f43aee4257e4263e5cac76b38fa9af1f35c3bf7eb252b19227d61ef78
MERGE_SHA=deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef
FORK_HEAD_SHA=1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef
FORK_BASE_SHA=cafebabecafebabecafebabecafebabecafebabecafebabecafebabecafebabe

case_a="$work_root/case-a"
mkdir -p "$case_a"
cat > "$case_a/event.json" <<EOF
{
  "workflow_run": {
    "id": 51209581763,
    "head_sha": "$HEAD_SHA",
    "head_commit": {"id": "$HEAD_SHA"},
    "head_branch": "feature",
    "head_repository": {"full_name": "octo/boreen"},
    "pull_requests": [
      {
        "number": 1,
        "head": {"sha": "$HEAD_SHA"},
        "base": {"sha": "$BASE_SHA"}
      }
    ]
  }
}
EOF
cat > "$case_a/pull-1.json" <<EOF
{
  "state": "open",
  "base": {"ref": "main", "sha": "$BASE_SHA"},
  "head": {"sha": "$HEAD_SHA"},
  "merge_commit_sha": "$MERGE_SHA"
}
EOF
cat > "$case_a/commit-$MERGE_SHA.json" <<EOF
{
  "sha": "$MERGE_SHA",
  "parents": [{"sha": "$BASE_SHA"}, {"sha": "$HEAD_SHA"}]
}
EOF
run_identity "$case_a"
assert_status "same-repo PR" "$case_a" 0
assert_output "same-repo PR" "$case_a" proceed true
assert_output "same-repo PR" "$case_a" pr-number 1
assert_output "same-repo PR" "$case_a" captured-head-sha "$HEAD_SHA"
assert_output "same-repo PR" "$case_a" current-head-sha "$HEAD_SHA"
assert_output "same-repo PR" "$case_a" base-sha "$BASE_SHA"
assert_output "same-repo PR" "$case_a" merge-sha "$MERGE_SHA"
assert_output "same-repo PR" "$case_a" stale false
pass "same-repo PR resolves identity from payload and PR JSON"

case_b="$work_root/case-b"
mkdir -p "$case_b"
cat > "$case_b/event.json" <<EOF
{
  "workflow_run": {
    "id": 51209581764,
    "head_sha": "$FORK_HEAD_SHA",
    "head_branch": "fork-fix",
    "head_repository": {"full_name": "forker/boreen"},
    "pull_requests": []
  }
}
EOF
cat > "$case_b/pulls-list.json" <<EOF
[
  {
    "number": 2,
    "base": {"ref": "main", "sha": "$FORK_BASE_SHA"},
    "head": {"sha": "$FORK_HEAD_SHA"},
    "merge_commit_sha": "$MERGE_SHA"
  }
]
EOF
cat > "$case_b/pull-2.json" <<EOF
{
  "state": "open",
  "base": {"ref": "main", "sha": "$FORK_BASE_SHA"},
  "head": {"sha": "$FORK_HEAD_SHA"},
  "merge_commit_sha": "$MERGE_SHA"
}
EOF
cat > "$case_b/commit-$MERGE_SHA.json" <<EOF
{
  "sha": "$MERGE_SHA",
  "parents": [{"sha": "$BASE_SHA"}, {"sha": "$HEAD_SHA"}]
}
EOF
run_identity "$case_b"
assert_status "fork PR" "$case_b" 0
assert_output "fork PR" "$case_b" proceed true
assert_output "fork PR" "$case_b" pr-number 2
assert_output "fork PR" "$case_b" captured-head-sha "$FORK_HEAD_SHA"
assert_output "fork PR" "$case_b" current-head-sha "$FORK_HEAD_SHA"
assert_output "fork PR" "$case_b" base-sha "$FORK_BASE_SHA"
assert_output "fork PR" "$case_b" merge-sha ""
assert_output "fork PR" "$case_b" stale false
pass "fork PR resolves base SHA from PR JSON and drops a merge SHA for a different base"

SHORT_SHA=$(printf '%s' "$HEAD_SHA" | cut -c1-39)
NON_HEX_SHA="${HEAD_SHA%?}g"

case_c="$work_root/case-c-short"
mkdir -p "$case_c"
cat > "$case_c/event.json" <<EOF
{
  "workflow_run": {
    "id": 51209581765,
    "head_sha": "$SHORT_SHA",
    "head_branch": "feature",
    "head_repository": {"full_name": "octo/boreen"},
    "pull_requests": []
  }
}
EOF
run_identity "$case_c"
assert_invalid_head "short head_sha" "$case_c"

case_d="$work_root/case-d-non-hex"
mkdir -p "$case_d"
cat > "$case_d/event.json" <<EOF
{
  "workflow_run": {
    "id": 51209581766,
    "head_sha": "$NON_HEX_SHA",
    "head_branch": "feature",
    "head_repository": {"full_name": "octo/boreen"},
    "pull_requests": []
  }
}
EOF
run_identity "$case_d"
assert_invalid_head "non-hex head_sha" "$case_d"

printf 'all profile report identity tests passed\n'
