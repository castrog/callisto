---
callisto-cli: patch
---

**Release tags reach exactly the destinations `git push origin` would.** Callisto now pushes, checks and confirms each release tag at every `origin` push URL, as Git resolves it.

- Before, only the first push URL was used, a URL Git had already rewritten could be rewritten again, and a `.git` suffix was added to the repository path, so a tag could land in, or be read from, the wrong repository.
- A tag counts as released only when every push URL holds it. A push URL that cannot be read leaves the release unfinished; it is never adopted as done.
- The push carries only the release tag: `push.followTags`, a mirror `origin` and `submodule.recurse` no longer push anything else.
- Push URLs that name different GitHub repositories, or that contain whitespace or control characters, are refused with E132 before any effect.
