---
callisto-cli: minor
---

**A local-path or `file://` `origin` previews like no `origin`.** `init` and `release --dry-run` work in such a repository, and a real release explains which `origin` it needs.

- `release --dry-run` shows the plan with one note saying why tags are not bound.
- `init` sets up the workspace and notes once that `origin` is not hosted.
- `callisto release` refuses it and names the accepted forms: an `https://` or `ssh://git@` URL, or `git@host:owner/repo`.
- The error never prints the URL; run `git remote get-url --push origin` to see it.
