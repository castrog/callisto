---
callisto-cli: patch
---

**A `log.follow` setting in your Git config no longer changes which commits Callisto reads.** With `log.follow=true`, a package with one directory had commits from before a rename counted toward its bump, and the release checks traced its manifest back past the rename. Each path's history is now the commits that changed that path.
