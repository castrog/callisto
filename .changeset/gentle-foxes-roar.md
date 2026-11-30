---
callisto-cli: patch
---

**Files whose path starts with a colon are no longer refused as ignored.** A plan writing `:core/Cargo.toml` is refused only when Git really ignores that file, not because `.gitignore` lists `core/`.
