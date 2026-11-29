---
callisto-cli: minor
---

**A non-hosted `origin` is treated like no `origin` by `init` and `release --dry-run`**

An `origin` that is a local path or a `file://` URL previews like no `origin`, and a real release says which forms it accepts.

- `release --dry-run` shows the plan with one note that says why tags are unbound.
- `init` accepts it the same way, since it never pushes, and says once that it is not hosted.
- A real `callisto release` refuses it with an error that names the accepted forms: an `https://` or `ssh://git@` URL, or `git@host:owner/repo`.
- The error never shows the `origin` value; run `git remote get-url --push origin` to see it.
