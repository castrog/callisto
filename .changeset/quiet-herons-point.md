---
callisto-cli: minor
---

**`release --dry-run` tells you to run `callisto version` first.** A preview that shows less than you expect now names the next step.

- It appears while changesets are waiting to be versioned for the packages being released, and when `release` has nothing to release yet.
- With `--package`, only the selected packages and their groups count.
- It does not appear in a prerelease cycle, where `callisto version` is already the next step.
