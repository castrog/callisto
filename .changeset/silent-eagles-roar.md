---
callisto-cli: patch
---

**Faster `callisto version` in a prerelease cycle on large workspaces.** Attributing `pre.json` baselines to their packages now starts the same few git processes however many packages the workspace has, where a package that moved or a key in another ecosystem's name cost several git processes each.
