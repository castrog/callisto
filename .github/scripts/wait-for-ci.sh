#!/usr/bin/env bash
# Waits for a successful push (main) or merge-queue run of callisto-ci.yml on each given commit; fails if one fails or none starts.
# Usage: wait-for-ci.sh <sha>...; empty and repeated SHAs are skipped. Needs GH_TOKEN and GITHUB_REPOSITORY.
set -euo pipefail

seen=" "
deadline=$((SECONDS + 45 * 60))
for sha in "$@"; do
  [[ -n "$sha" && "$seen" != *" $sha "* ]] || continue
  seen+="$sha "
  while true; do
    # Pull request runs do not count: they execute the PR's own copy of the CI workflow.
    state=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/callisto-ci.yml/runs?head_sha=$sha&per_page=100" \
      --jq '[.workflow_runs[] | select((.event == "push" and .head_branch == "main") or
        (.event == "merge_group" and (.head_branch // "" | startswith("gh-readonly-queue/main/"))))]
        | if any(.conclusion == "success") then "success"
          elif any(.status != "completed") then "pending"
          elif length == 0 then "missing"
          else "failure" end')
    case "$state" in
      success)
        echo "CI passed for $sha"
        break
        ;;
      failure)
        echo "::error::CI failed for $sha; re-run it, then re-run this workflow"
        exit 1
        ;;
    esac
    # CI starts alongside the push, so a run still missing after 5 minutes never will.
    if [[ "$state" == missing && $SECONDS -ge 300 ]]; then
      echo "::error::no push or merge-queue CI run exists for $sha"
      exit 1
    fi
    if [[ $SECONDS -ge $deadline ]]; then
      echo "::error::CI for $sha did not finish within 45 minutes"
      exit 1
    fi
    sleep 30
  done
done
