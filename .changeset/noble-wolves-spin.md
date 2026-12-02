---
callisto-cli: patch
---

**Your Git config no longer changes which history Callisto reads.** `log.follow`, `log.diffMerges`, `log.showRoot` and `diff.renames` used to change what `version` and `release` found in history; each read now gives the same answer under any of them.

- `log.follow=true` traced a release decision file back past a rename, so release checks saw commits from before it.
- `log.diffMerges=off` hid the files a merge changed, so `release` could miss the merge that landed a version change, and the changelog could lose the pull request that added a changeset.
- `log.showRoot=false` hid a pre-release state file added in the repository's first commit.
- `diff.renames` dropped the pull request link for a changeset that was renamed.
