---
callisto-cli: patch
---

**A failed tool's own error now reaches you.** When pnpm, twine, git or another tool fails, the error shows its exit status as a plain number (`exited with status 1`, or `was killed by a signal`) and the end of what the tool printed on stderr and stdout, so pnpm's message on stdout is no longer lost. Credentials stay redacted.
