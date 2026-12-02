#!/usr/bin/env bash
# Writes code=false only when a pull request or merge group changes nothing but changesets and Markdown, so the heavy
# jobs can skip. docs/errors.md is read by a test, so it counts as code. Every other event writes code=true.
set -euo pipefail

# Succeeds when the diff touches the pathspecs; --no-renames reports a moved file's old path too.
touches() {
  local status=0
  git diff --quiet --no-renames "${BASE}" HEAD -- "$@" || status=$?
  case "${status}" in
    0) return 1 ;;
    1) return 0 ;;
    *) exit "${status}" ;;
  esac
}

code=true
case "${EVENT}" in
  pull_request | merge_group)
    if ! touches . ':(exclude).changeset/' ':(exclude)*.md' && ! touches docs/errors.md; then
      code=false
    fi
    ;;
esac
echo "code=${code}" >>"${GITHUB_OUTPUT}"
