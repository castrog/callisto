---
callisto-cli: patch
---

**Very large workspaces no longer fail with "Argument list too long".** `version` and `release` now split git commands that name every package's files across as many runs as the system allows, so workspaces with thousands of packages stage, check and read history as smaller ones do.
