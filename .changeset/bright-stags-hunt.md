---
callisto-cli: minor
---

**`setup-callisto` and `callisto-action` no longer install moon.** Jobs that only run Callisto skip the moon and proto download.

**Breaking:** Both actions used to install moon 2.6.3 and the `.prototools` toolchain through `moonrepo/setup-toolchain`. They now install only Rust and Callisto.

**Action:** If a job runs moon after either action, add `uses: moonrepo/setup-toolchain@<sha>` to that job before the moon step.
