#!/usr/bin/env bash
# Exercise the shared release-artifact shell contract without compiling each
# target. CI's runner matrix performs the real builds; this test protects the
# tuple allowlist and command selection on every workflow-contract change.
set -euo pipefail

root=$(mktemp -d "${TMPDIR:-/tmp}/callisto.XXXXXX")
[[ -n "$root" && -d "$root" ]] || { echo "mktemp -d failed" >&2; exit 1; }
trap 'rm -rf "$root"' EXIT
source_root="$root/source"
bin_dir="$root/bin"
log="$root/calls.log"
mkdir -p "$source_root" "$bin_dir"

write_stub() {
  local name="$1"
  local body="$2"
  printf '%s\n' '#!/usr/bin/env bash' 'set -euo pipefail' "$body" > "$bin_dir/$name"
  chmod +x "$bin_dir/$name"
}

write_stub rustup 'printf "rustup %s\\n" "$*" >> "$CALLISTO_TEST_LOG"'
write_stub cargo 'printf "cargo %s\\n" "$*" >> "$CALLISTO_TEST_LOG"'
write_stub cross '
printf "cross %s\\n" "$*" >> "$CALLISTO_TEST_LOG"
mkdir -p "$PWD/target/x86_64-unknown-linux-musl/release"
printf binary > "$PWD/target/x86_64-unknown-linux-musl/release/callisto"'
write_stub tar '
printf "tar %s\\n" "$*" >> "$CALLISTO_TEST_LOG"
while [[ "$#" -gt 0 ]]; do
  if [[ "$1" == "-czf" ]]; then
    printf archive > "$2"
    exit 0
  fi
  shift
done
exit 1'

mkdir -p "$source_root/target/aarch64-apple-darwin/release" \
  "$source_root/target/x86_64-apple-darwin/release" \
  "$source_root/target/x86_64-unknown-linux-gnu/release"
printf binary > "$source_root/target/aarch64-apple-darwin/release/callisto"
printf binary > "$source_root/target/x86_64-apple-darwin/release/callisto"
printf binary > "$source_root/target/x86_64-unknown-linux-gnu/release/callisto"

build() {
  local kind="$1" artifacts="$2" output="$3"
  CALLISTO_TEST_LOG="$log" \
    CALLISTO_RELEASE_ARTIFACT_KIND="$kind" \
    CALLISTO_RELEASE_ARTIFACTS="$artifacts" \
    CALLISTO_RELEASE_SOURCE_ROOT="$source_root" \
    CALLISTO_RELEASE_ARTIFACT_DIR="$output" \
    PATH="$bin_dir:$PATH" \
    bash .github/scripts/build-release-artifact.sh
}

pair() {
  printf '{"target": "%s", "asset": "%s"}' "$1" "$2"
}

rejects() {
  local description="$1" kind="$2" artifacts="$3"
  : > "$log"
  if build "$kind" "$artifacts" "$root/rejected"; then
    printf '%s unexpectedly succeeded\n' "$description" >&2
    exit 1
  fi
  if [[ -s "$log" ]]; then
    printf '%s built before it was rejected:\n' "$description" >&2
    cat "$log" >&2
    exit 1
  fi
}

apple_arm=$(pair aarch64-apple-darwin callisto-aarch64-apple-darwin.tar.gz)
apple_intel=$(pair x86_64-apple-darwin callisto-x86_64-apple-darwin.tar.gz)
build cli "[$apple_arm, $apple_intel]" "$root/macos"
test -f "$root/macos/callisto-aarch64-apple-darwin.tar.gz"
test -f "$root/macos/callisto-x86_64-apple-darwin.tar.gz"
# Both Apple targets come from one cargo invocation.
[[ "$(rg -c '^cargo ' "$log")" == 1 ]]
rg -Fx 'cargo build --locked --release -p callisto-cli --target aarch64-apple-darwin --target x86_64-apple-darwin' "$log" > /dev/null

build cli "[$(pair x86_64-unknown-linux-gnu callisto-x86_64-unknown-linux-gnu.tar.gz)]" "$root/linux-gnu"
test -f "$root/linux-gnu/callisto-x86_64-unknown-linux-gnu.tar.gz"

build cross "[$(pair x86_64-unknown-linux-musl callisto-x86_64-unknown-linux-musl.tar.gz)]" "$root/linux-musl"
test -f "$root/linux-musl/callisto-x86_64-unknown-linux-musl.tar.gz"
rg -F 'cargo install cross --locked --version 0.2.5' "$log" > /dev/null
rg -F 'cross build --locked --release -p callisto-cli --target x86_64-unknown-linux-musl' "$log" > /dev/null

rejects 'an unsupported release artifact tuple' cli "[$(pair wasm32-wasip1 wrong.tar.gz)]"
# The moon plugin artifact was removed; its old tuple must stay rejected.
rejects 'the removed wasm release artifact tuple' wasm "[$(pair wasm32-wasip1 callisto-moon.wasm)]"
rejects 'a list with one unsupported tuple' cli "[$apple_arm, $(pair x86_64-apple-darwin wrong.tar.gz)]"
rejects 'an empty artifact list' cli '[]'

printf 'PASS: shared release artifact build script validates all declared tuples\n'
