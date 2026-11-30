---
callisto-cli: patch
---

**Python version ranges keep their precision when a bound has a suffix.** A dependent requirement with a post, dev or pre-release bound is rewritten at the precision it was written with.

- `>=1.2.3.post1,<1.3` becomes `>=1.2.4,<1.3` instead of widening to `<2`.
- `~=1.2.post1` becomes `~=1.2` instead of narrowing to `~=1.2.1`.
