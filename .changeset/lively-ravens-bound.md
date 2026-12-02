---
callisto-cli: patch
---

**A failed `callisto init` can be run again.** If `init` cannot write `.changeset/README.md`, it stops before writing `callisto.toml`, so rerunning it once the directory is writable finishes the setup.
