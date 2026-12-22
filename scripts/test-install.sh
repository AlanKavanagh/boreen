#!/bin/sh
set -eu

fail() {
  printf 'test-install: failed: %s\n' "$*" >&2
  exit 1
}

pass() {
  printf 'ok - %s\n' "$*"
}

repo_root=$(unset CDPATH; cd -- "$(dirname -- "$0")/.." && pwd)
installer="$repo_root/install.sh"
install_shell=${BOREEN_TEST_SHELL:-sh}
install_shell_path=$(command -v "$install_shell" || true)
[ -n "$install_shell_path" ] || fail "shell not found: $install_shell"
work_root=$(mktemp -d "${TMPDIR:-/tmp}/boreen-install-test.XXXXXX")
server_pid=""
server_root="$work_root/server"
methods_root="$work_root/methods"
work_tmp="$work_root/tmp"

cleanup() {
  if [ -n "$server_pid" ]; then
    kill "$server_pid" 2>/dev/null || true
    wait "$server_pid" 2>/dev/null || true
  fi
  rm -rf "$work_root"
}

trap cleanup 0
trap 'exit 1' HUP INT TERM

sha256_hex() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{ print $1 }'
  else
    shasum -a 256 "$1" | awk '{ print $1 }'
  fi
}

make_archive() {
  archive=$1
  target=$2
  marker=$3
  staging="$work_root/staging-$target-$marker"
  rm -rf "$staging"
  mkdir -p "$staging"
  {
    printf '#!/bin/sh\n'
    printf 'printf "%%s\\n" "%s"\n' "$marker"
  } > "$staging/boreen"
  chmod 0755 "$staging/boreen"
  cp "$repo_root/LICENSE" "$staging/LICENSE"
  COPYFILE_DISABLE=1 tar -czf "$archive" -C "$staging" boreen LICENSE
}

add_symlink() {
  command_name=$1
  destination=$2
  resolved=$(command -v "$command_name" 2>/dev/null || true)
  if [ -n "$resolved" ]; then
    ln -sf "$resolved" "$destination/$command_name"
  fi
}

make_tools() {
  directory=$1
  shift
  mkdir -p "$directory"
  for command_name in sh cat cp chmod mkdir mktemp mv rm awk grep gzip tar uname; do
    add_symlink "$command_name" "$directory"
  done
  if command -v sha256sum >/dev/null 2>&1; then
    add_symlink sha256sum "$directory"
  else
    add_symlink shasum "$directory"
  fi
  for command_name in "$@"; do
    add_symlink "$command_name" "$directory"
  done
}

make_fake_uname() {
  directory=$1
  mkdir -p "$directory"
  cat > "$directory/uname" <<'EOF'
#!/bin/sh
case "${1:-}" in
  -s) printf '%s\n' "${FAKE_UNAME_S:-Linux}" ;;
  -m) printf '%s\n' "${FAKE_UNAME_M:-x86_64}" ;;
  *) printf '%s\n' "faked" ;;
esac
EOF
  chmod 0755 "$directory/uname"
}

run_installer() {
  test_name=$1
  os_name=$2
  arch_name=$3
  install_dir=$4
  tools_dir=$5
  PATH="$work_root/fake-uname:$tools_dir" \
    FAKE_UNAME_S="$os_name" \
    FAKE_UNAME_M="$arch_name" \
    TMPDIR="$work_tmp" \
    BOREEN_INSTALL_DIR="$install_dir" \
    BOREEN_RELEASE_BASE_URL="http://127.0.0.1:$port" \
    BOREEN_VERSION="${BOREEN_VERSION:-}" \
    "$install_shell_path" "$installer" > "$work_root/$test_name.out" 2> "$work_root/$test_name.err"
}

assert_temp_clean() {
  if find "$work_tmp" -mindepth 1 -print -quit | grep -q .; then
    fail "temporary directory was not cleaned after $1"
  fi
}

write_checksums() {
  directory=$1
  {
    for target in $targets; do
      archive="$directory/boreen-$target.tar.gz"
      printf '%s  %s\n' "$(sha256_hex "$archive")" "boreen-$target.tar.gz"
    done
  } > "$directory/sha256sums.txt"
}

mkdir -p "$server_root/latest/download" "$server_root/download/v0.1.0" "$methods_root" "$work_tmp"
make_fake_uname "$work_root/fake-uname"

targets="x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin"
for target in $targets; do
  make_archive "$server_root/latest/download/boreen-$target.tar.gz" "$target" "latest-$target"
  make_archive "$server_root/download/v0.1.0/boreen-$target.tar.gz" "$target" "pinned-$target"
done
write_checksums "$server_root/latest/download"
write_checksums "$server_root/download/v0.1.0"
printf 'ready\n' > "$server_root/ready.txt"

port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()')
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$server_root" >/dev/null 2>&1 &
server_pid=$!

attempt=0
until python3 -c "import urllib.request; urllib.request.urlopen('http://127.0.0.1:$port/ready.txt')" >/dev/null 2>&1; do
  attempt=$((attempt + 1))
  [ "$attempt" -lt 50 ] || fail "local release server did not start"
  sleep 0.1
done

make_tools "$methods_root/curl-only" curl
make_tools "$methods_root/wget-only"
if command -v wget >/dev/null 2>&1; then
  add_symlink wget "$methods_root/wget-only"
else
  cat > "$methods_root/wget-only/wget" <<'EOF'
#!/bin/sh
# Minimal wget shim for hosts without wget; install.sh calls wget -q -O <out> <url>.
if [ "${1:-}" = "--help" ]; then
  exit 2
fi
if [ "${1:-}" = "-q" ] && [ "${2:-}" = "-O" ]; then
  out=$3
  url=$4
  exec /usr/bin/curl -fsSL "$url" -o "$out"
fi
exit 1
EOF
  chmod 0755 "$methods_root/wget-only/wget"
fi
make_tools "$methods_root/no-downloader"

test_mapping() {
  os_name=$1
  arch_name=$2
  expected_target=$3
  install_dir="$work_root/install-$expected_target"
  run_installer "mapping-$expected_target" "$os_name" "$arch_name" "$install_dir" "$methods_root/curl-only"
  [ -x "$install_dir/boreen" ] || fail "missing executable for $expected_target"
  [ "$("$install_dir/boreen")" = "latest-$expected_target" ] || fail "wrong asset selected for $expected_target"
  grep -q "export PATH=" "$work_root/mapping-$expected_target.err" || fail "missing PATH hint for $expected_target"
  assert_temp_clean "$expected_target"
  pass "mapping $expected_target"
}

test_mapping Linux x86_64 x86_64-unknown-linux-musl
test_mapping Linux aarch64 aarch64-unknown-linux-musl
test_mapping Darwin x86_64 x86_64-apple-darwin
test_mapping Darwin arm64 aarch64-apple-darwin

pinned_dir="$work_root/install-pinned"
BOREEN_VERSION=v0.1.0
run_installer pinned Linux x86_64 "$pinned_dir" "$methods_root/curl-only"
unset BOREEN_VERSION
[ "$("$pinned_dir/boreen")" = "pinned-x86_64-unknown-linux-musl" ] || fail "pinned version did not fetch pinned asset"
assert_temp_clean "pinned version"
pass "pinned version URL and v-prefix normalization"

wget_dir="$work_root/install-wget"
run_installer wget-fallback Linux x86_64 "$wget_dir" "$methods_root/wget-only"
[ "$("$wget_dir/boreen")" = "latest-x86_64-unknown-linux-musl" ] || fail "wget fallback installed wrong asset"
pass "wget fallback"

existing_dir="$work_root/install-existing"
mkdir -p "$existing_dir"
printf 'old binary\n' > "$existing_dir/boreen"
cp "$server_root/latest/download/sha256sums.txt" "$work_root/checksums.good"
awk '$2 == "boreen-x86_64-unknown-linux-musl.tar.gz" { $1 = "0000000000000000000000000000000000000000000000000000000000000000" } { print }' \
  "$work_root/checksums.good" > "$server_root/latest/download/sha256sums.txt"
if run_installer checksum-mismatch Linux x86_64 "$existing_dir" "$methods_root/curl-only"; then
  fail "checksum mismatch should have failed"
fi
grep -q "checksum mismatch" "$work_root/checksum-mismatch.err" || fail "checksum mismatch message missing"
[ "$(cat "$existing_dir/boreen")" = "old binary" ] || fail "checksum mismatch modified existing binary"
assert_temp_clean "checksum mismatch"
pass "checksum mismatch preserves existing binary"

awk '$2 != "boreen-x86_64-unknown-linux-musl.tar.gz" { print }' \
  "$work_root/checksums.good" > "$server_root/latest/download/sha256sums.txt"
if run_installer missing-checksum Linux x86_64 "$existing_dir" "$methods_root/curl-only"; then
  fail "missing checksum entry should have failed"
fi
grep -q "no checksum entry" "$work_root/missing-checksum.err" || fail "missing checksum message missing"
cp "$work_root/checksums.good" "$server_root/latest/download/sha256sums.txt"
pass "missing checksum entry rejected"

if run_installer unsupported-os FreeBSD x86_64 "$work_root/install-bad-os" "$methods_root/curl-only"; then
  fail "unsupported OS should have failed"
fi
grep -q "unsupported operating system" "$work_root/unsupported-os.err" || fail "unsupported OS message missing"
pass "unsupported OS rejected"

if run_installer unsupported-arch Linux riscv64 "$work_root/install-bad-arch" "$methods_root/curl-only"; then
  fail "unsupported architecture should have failed"
fi
grep -q "unsupported architecture" "$work_root/unsupported-arch.err" || fail "unsupported architecture message missing"
pass "unsupported architecture rejected"

if run_installer no-downloader Linux x86_64 "$work_root/install-no-dl" "$methods_root/no-downloader"; then
  fail "missing downloader should have failed"
fi
grep -q "curl nor wget" "$work_root/no-downloader.err" || fail "missing downloader message missing"
assert_temp_clean "no downloader"
pass "missing downloader rejected"

if PATH="$work_root/fake-uname:$methods_root/curl-only" \
  FAKE_UNAME_S=Linux \
  FAKE_UNAME_M=x86_64 \
  TMPDIR="$work_tmp" \
  BOREEN_INSTALL_DIR="$work_root/install-invalid-base" \
  BOREEN_RELEASE_BASE_URL="http://example.com" \
  "$install_shell_path" "$installer" > "$work_root/invalid-base.out" 2> "$work_root/invalid-base.err"; then
  fail "non-HTTPS release base should have failed"
fi
grep -q "must use https" "$work_root/invalid-base.err" || fail "invalid base URL message missing"
pass "non-HTTPS release base rejected"

printf 'all installer tests passed\n'
