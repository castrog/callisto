---
callisto-cli: patch
---

**Faster `status`, `version` and `release` on large workspaces whose packages moved or share names.** Working out which package owned a `pre.json` baseline or a tag now starts the same few git processes however many packages the workspace has.

- Before, each package that had moved since its tag or since the prerelease began, and each `pre.json` key in another ecosystem's name, cost several git processes.
