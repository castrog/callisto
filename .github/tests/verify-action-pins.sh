#!/usr/bin/env bash
# zizmor requires hash pins; this adds what it cannot see: a digest on docker:// actions, one commit per action across
# .github and the generated-workflow templates, and CODEOWNERS coverage of the workflows and actions.
set -euo pipefail

status=0
uses=(--no-heading --glob '*.yml' --glob '*.yaml' --glob '*.tmpl' .github crates/callisto-graph/src/templates)
# zizmor's regular persona accepts a tag-pinned docker:// action.
if rg --line-number '^\s*(?:- )?uses:\s*docker://' "${uses[@]}" | rg -v '@sha256:[0-9a-f]{64}(\s|$)' >&2; then
  printf 'docker:// actions must be pinned by digest\n' >&2
  status=1
fi
# Local (./, $/) and template-placeholder (@__NAME__) references carry no external pin.
drift=$(rg --no-filename --only-matching --replace '$1 $2' '^\s*(?:- )?uses:\s*([^.$\s][^@\s]*)@(\S+)' "${uses[@]}" \
  | rg -v ' __[A-Z_]+__$' | sort -u \
  | awk '{ seen[$1] = seen[$1] " " $2; count[$1]++ } END { for (name in count) if (count[name] > 1) print name ":" seen[name] }')
if [[ -n "$drift" ]]; then
  printf 'an action is pinned to more than one commit:\n%s\n' "$drift" >&2
  status=1
fi
codeowners=.github/CODEOWNERS
if [[ ! -f "$codeowners" ]] \
  || ! rg -q '^/\.github/workflows/\s+@[^[:space:]]+$' "$codeowners" \
  || ! rg -q '^/\.github/actions/\s+@[^[:space:]]+$' "$codeowners"; then
  printf 'CODEOWNERS must cover .github/workflows/ and .github/actions/ with a real owner\n' >&2
  status=1
fi
exit "$status"
