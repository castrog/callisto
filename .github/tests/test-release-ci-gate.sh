#!/usr/bin/env bash
# Runs the release workflow's CI gate against faked CI run lists.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
workflow="${WORKFLOW_FILE:-$root/.github/workflows/callisto-release.yml}"
dir="$(mktemp -d "${TMPDIR:-/tmp}/callisto.XXXXXX")"
[[ -n "$dir" && -d "$dir" ]] || { echo "mktemp -d failed" >&2; exit 1; }
trap 'rm -rf "$dir"' EXIT
if command -v yq > /dev/null; then
  yq -r '.jobs.verify.steps[0].run' "$workflow" > "$dir/verify.sh"
else
  python3 - "$workflow" > "$dir/verify.sh" <<'PY'
import sys
import yaml
print(yaml.safe_load(open(sys.argv[1]))["jobs"]["verify"]["steps"][0]["run"])
PY
fi

cat > "$dir/gh" <<'SH'
#!/usr/bin/env bash
[[ "$1" == api && "$3" == --jq ]] || exit 90
sha="${2#*head_sha=}"
sha="${sha%%&*}"
runs="$RUNS_DIR/$sha.json"
[[ -f "$runs" ]] || runs=/dev/null
jq -r "$4" < <(jq -s '{workflow_runs: .}' "$runs")
SH
chmod +x "$dir/gh"
export PATH="$dir:$PATH" GITHUB_REPOSITORY=owner/repo RUNS_DIR="$dir/runs"
mkdir -p "$RUNS_DIR"

trigger=1111111111111111111111111111111111111111
source=2222222222222222222222222222222222222222
export GITHUB_SHA="$trigger" RELEASE_SOURCE_SHA=''

runs() { # sha, then event:conclusion pairs
  local sha="$1" event conclusion
  shift
  : > "$RUNS_DIR/$sha.json"
  for pair in "$@"; do
    event="${pair%%:*}" conclusion="${pair#*:}"
    branch=main
    [[ "$event" == merge_group ]] && branch="gh-readonly-queue/main/pr-1-$sha"
    printf '{"event":"%s","head_branch":"%s","status":"completed","conclusion":"%s"}\n' \
      "$event" "$branch" "$conclusion" >> "$RUNS_DIR/$sha.json"
  done
}
passes() { bash "$dir/verify.sh" > "$dir/out" 2>&1; }
expect_fail() {
  if passes; then
    echo "release CI gate accepted: $1" >&2
    exit 1
  fi
}

runs "$trigger" push:success
expect_fail 'a push run, which only warms caches, as proof that CI passed'

runs "$trigger" push:success merge_group:failure
expect_fail 'a failed merge-queue run next to a successful push run'

runs "$trigger" merge_group:success
passes || { cat "$dir/out" >&2; echo 'release CI gate rejected a passing merge-queue run' >&2; exit 1; }

export RELEASE_SOURCE_SHA="$source"
runs "$source" merge_group:failure
expect_fail 'a selected release source whose own CI failed'

rm "$RUNS_DIR/$source.json"
expect_fail 'a selected release source with no CI run'

runs "$source" merge_group:success
passes || { cat "$dir/out" >&2; echo 'release CI gate rejected a passing release source' >&2; exit 1; }

echo 'release CI gate checks passed'
