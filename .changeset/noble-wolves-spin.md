---
callisto-cli: patch
---

**Your Git config no longer changes which history `version` and `release` read.** Settings such as `log.follow`, `log.diffMerges=off`, `log.showRoot=false` and `diff.renames` could hide a merge's files, a file added in the first commit or a renamed changeset's pull request; Callisto now reads the same history under any of them.
