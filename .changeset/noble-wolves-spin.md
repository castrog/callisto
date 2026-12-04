---
callisto-cli: patch
---

**`version` and `release` read renamed changesets and files correctly, and your Git config no longer changes which history they read.** A renamed changeset now keeps the pull request that renamed it, and settings such as `log.follow`, `log.diffMerges=off`, `log.showRoot=false` and `diff.renames` no longer hide a merge's files, a file added in the first commit or a staged manifest removal.
