---
callisto-cli: minor
---

**Callisto reads only the release files it writes.** Before 1.0, each build refuses a release decision written by another Callisto version instead of guessing how to read it, so a release never runs from a file this build does not understand.

**Breaking:** Release decision files (`.callisto/release-decision.json`) written by older Callisto versions were still read, by `release plan` and inside release intents. They are now refused: `release plan --from-release-commit` fails with E166, and its help says to re-run `callisto version`.

**Action:** After upgrading, re-run `callisto version` on an open release PR to rewrite its decision, then re-run `callisto release plan` for a fresh release intent.
