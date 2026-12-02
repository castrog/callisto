---
callisto-cli: minor
---

**`setup-callisto` always verifies the Callisto release it installs.** The job that holds your publish credentials only runs a binary the Callisto release workflow attested.

**Breaking:** `setup-callisto` no longer accepts the `verification` input and never falls back to crates.io. It downloads the release archive and runs `gh attestation verify` before extracting it; a missing platform asset, a failed verification or a missing `gh` fails the step.

**Action:** Remove `verification:` from your workflow. On runners without `gh`, or on other CI systems, follow `docs/install-in-ci.md`.

- GitHub-hosted runners include `gh`, so most workflows need no other change.
- The `version` input takes `latest`, a version such as `0.21.0`, or a tag such as `callisto@0.21.0`.
- Releases made before the first attested release cannot be installed by the action.
