---
callisto-cli: patch
---

**Release tags reach exactly the repositories `git push origin` would.** Callisto pushes, checks and confirms each release tag at every `origin` push URL, as Git resolves it.

- A tag counts as released only when every push URL holds it; a push URL that cannot be read leaves the release unfinished.
- The push carries only the release tag: `push.followTags`, a mirror `origin` and `submodule.recurse` add nothing.
- Push URLs naming different GitHub repositories, or containing whitespace or control characters, are refused with E132 before anything happens.
