---
callisto-cli: patch
---

**`release --dry-run` says when it could not check a package name.** When the registry cannot be reached, the preview still shows the plan and adds a note naming each first release whose name it could not check, instead of looking as if the name were free.
