---
callisto-cli: patch
---

**Package names with whitespace at either end are no longer lost from changesets.** `callisto add` quotes such names, so `status` reads the change back.

- A package name with a line break fails with E268 before anything is written.
