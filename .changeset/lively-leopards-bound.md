---
callisto-cli: patch
---

**Very large workspaces no longer fail with "Argument list too long".** `version` and `release` now split git commands that name every package's files across as many runs as the system allows, so workspaces with thousands of packages stage, check and read history as smaller ones do.

- `release` also warns again about last-release tags missing from `origin` in such workspaces; it used to say nothing there.
- Limit: `cargo package` still takes every crate of a release on one command line, so a release of tens of thousands of crates can still hit the limit.
