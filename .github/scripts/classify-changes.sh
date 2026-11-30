#!/usr/bin/env bash
# Writes code=false only when a pull request or merge group changes nothing but changesets and Markdown, so the heavy
# jobs can skip. docs/errors.md is read by a test, so it counts as code. Every other event writes code=true.
set -euo pipefail

code=true
case "${EVENT}" in
  pull_request | merge_group)
    changed=$(git diff --name-only "${BASE}" HEAD)
    if ! grep -vE '^\.changeset/|\.md$' <<<"${changed}" | grep -q . && ! grep -qx 'docs/errors.md' <<<"${changed}"; then
      code=false
    fi
    ;;
esac
echo "code=${code}" >>"${GITHUB_OUTPUT}"
