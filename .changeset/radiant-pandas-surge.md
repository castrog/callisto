---
callisto-cli: patch
---

**A release is no longer refused over a dependency in a manifest it does not publish.** Releasing only a crate proceeds even when the same package's npm manifest depends on something you have not released.

- A dependency is required only when the dependent's own manifest declares it and the dependency publishes to that registry.
