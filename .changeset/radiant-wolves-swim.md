---
callisto-cli: patch
---

**Callisto's git commands behave the same on every machine.** Git never waits on a credential prompt, and your git settings and language no longer change what Callisto reads.

- A missing credential fails the command instead of hanging.
- Colour and path settings such as `color.grep` and `grep.fullName` no longer hide which package owned an older tag.
- An `origin` push URL containing a line break is refused with E132 before anything happens.
