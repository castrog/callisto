#!/usr/bin/env bash
# Behavior test for .github/scripts/wait-for-ci.sh with a stubbed gh whose runs are filtered by the script's own jq.
set -u
script="$(cd "$(dirname "${BASH_SOURCE[0]}")/../scripts" && pwd)/wait-for-ci.sh"
fail=0
dir="$(mktemp -d "${TMPDIR:-/tmp}/callisto.XXXXXX")"
[[ -n "$dir" && -d "$dir" ]] || { echo "mktemp -d failed" >&2; exit 1; }
trap 'rm -rf "$dir"' EXIT

cat > "$dir/harness" <<'STUBS'
# Serves runs/<sha>.<poll> (the last one once polls run out) through the --jq filter the script passes.
gh() {
  local url="$2" filter="$4" sha count file
  sha="${url##*head_sha=}"; sha="${sha%%&*}"
  count=$(( $(cat "$RUNS_DIR/$sha.polls" 2>/dev/null || echo 0) + 1 ))
  echo "$count" > "$RUNS_DIR/$sha.polls"
  file="$RUNS_DIR/$sha.$count"
  [[ -f "$file" ]] || file="$(ls "$RUNS_DIR/$sha".[0-9]* 2>/dev/null | sort -t. -k2 -n | tail -1)"
  [[ -n "$file" ]] || file=/dev/null
  { echo '{"workflow_runs":['; cat "$file" 2>/dev/null; echo ']}'; } | jq -r "$filter"
}
sleep() { SECONDS=$((SECONDS + $1)); }
STUBS

run_case() { # <sha>... ; runs come from $dir/runs
  GITHUB_REPOSITORY=owner/repo RUNS_DIR="$dir/runs" \
    bash -c 'source "$1"; shift; source "$@"' -- "$dir/harness" "$script" "$@" > "$dir/out" 2>&1
}
reset_runs() { rm -rf "$dir/runs"; mkdir -p "$dir/runs"; }
run() { # <event> <branch> <status> <conclusion>
  printf '{"event":"%s","head_branch":"%s","status":"%s","conclusion":%s}' "$1" "$2" "$3" "$4"
}
verdict() { # <name> <0 when it holds>
  if [[ "$2" == 0 ]]; then echo "PASS: $1"; else echo "FAIL: $1"; cat "$dir/out"; fail=1; fi
}

head=1111111111111111111111111111111111111111
source_sha=2222222222222222222222222222222222222222

reset_runs
run push main completed '"success"' > "$dir/runs/$head.1"
run push main completed '"success"' > "$dir/runs/$source_sha.1"
run_case "$head" "$source_sha"
verdict 'a release source with a successful push run on main passes' $?

reset_runs
run push main completed '"success"' > "$dir/runs/$head.1"
run merge_group gh-readonly-queue/main/pr-9-abc completed '"success"' > "$dir/runs/$source_sha.1"
run_case "$head" "$source_sha"
verdict 'a release source with a successful merge-queue run passes' $?

reset_runs
run push main completed '"success"' > "$dir/runs/$head.1"
run_case "$head" "$source_sha"; code=$?
[[ $code != 0 ]] && grep -q "no push or merge-queue CI run exists for $source_sha" "$dir/out"
verdict 'a release source with no CI run fails although the triggering commit passed' $?

reset_runs
run push main completed '"success"' > "$dir/runs/$head.1"
run push main completed '"failure"' > "$dir/runs/$source_sha.1"
run_case "$head" "$source_sha"; code=$?
[[ $code != 0 ]] && grep -q "CI failed for $source_sha" "$dir/out"
verdict 'a release source whose CI failed fails although the triggering commit passed' $?

reset_runs
run push main completed '"success"' > "$dir/runs/$head.1"
run pull_request feature completed '"success"' > "$dir/runs/$source_sha.1"
run_case "$head" "$source_sha"; code=$?
[[ $code != 0 ]]
verdict 'a pull request run does not count for the release source' $?

reset_runs
run push main completed '"success"' > "$dir/runs/$head.1"
run push main in_progress null > "$dir/runs/$source_sha.1"
run push main in_progress null > "$dir/runs/$source_sha.2"
run push main completed '"success"' > "$dir/runs/$source_sha.3"
run_case "$head" "$source_sha"; code=$?
[[ $code == 0 && "$(cat "$dir/runs/$source_sha.polls")" == 3 ]]
verdict 'a release source whose CI is still running passes once it succeeds' $?

reset_runs
run push main completed '"success"' > "$dir/runs/$head.1"
run push main in_progress null > "$dir/runs/$source_sha.1"
run_case "$head" "$source_sha"; code=$?
[[ $code != 0 ]] && grep -q "did not finish within 45 minutes" "$dir/out"
verdict 'CI that never finishes fails at the deadline' $?

reset_runs
run push main completed '"success"' > "$dir/runs/$head.1"
run_case "$head" "$head"; code=$?
[[ $code == 0 && "$(cat "$dir/runs/$head.polls")" == 1 ]]
verdict 'a release source equal to the triggering commit is checked once' $?

exit "$fail"
