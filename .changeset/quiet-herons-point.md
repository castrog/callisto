---
callisto-cli: minor
---

**`release --dry-run` says to run `callisto version` first when versions are still pending**

A preview that shows less than you expect now points to the next step instead of leaving you to work it out.

- `release --dry-run` says to run `callisto version` (or merge the release PR) first while it has work for the packages being released.
- `release` says it too when there is nothing to release yet or the selection is not a release.
- With `--package`, only work for the selected packages and their groups counts.
- It reads changesets only, so it works in a shallow clone too.
- When a release is planned, `release --dry-run --format json` also lists the note in the report's `diagnostics`.
- With nothing to release, the note is on stderr only.
- It is not shown in a prerelease cycle, where `callisto version` is already the next step.
- If the check cannot run, one note names the error code; run `callisto status` for the cause.
