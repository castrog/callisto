---
callisto-cli: minor
---

**Callisto reads only the release files it writes.** Before 1.0, each build refuses a release decision written by another Callisto version instead of guessing how to read it, so a release never runs from a file this build does not understand.

**Breaking:** Release decision files (`.callisto/release-decision.json`) written by older Callisto versions were still read, by `release plan`, `release pending` and inside release intents. They are now refused with E166, naming the version found. `release pending` still recognizes a release an older version finished, so it keeps finding newer unfinished releases.

**Action:** Before upgrading, finish any merged release with the Callisto version that made it. After upgrading, re-run the release-PR workflow so an open release PR is written again with a new decision.
