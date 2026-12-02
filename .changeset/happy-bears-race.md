---
callisto-cli: patch
---

**A crates.io-only release no longer fails with a false dependency cycle (E104).** A package with both a `Cargo.toml` and a `package.json` releases its crates even when its npm manifests depend on each other.

- A cycle among packages the release actually publishes still fails with E104.
