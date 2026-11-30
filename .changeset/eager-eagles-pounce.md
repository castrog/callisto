---
callisto-cli: patch
---

**`callisto init` always ends with its next steps.** They print even when no workflow was written, and point at `callisto version --dry-run` to preview the bumps.

- With a workflow, they say to turn on "Allow GitHub Actions to create and approve pull requests" (Settings, Actions, General); the release PR job also names that setting when GitHub refuses the PR.
- The `callisto add` wizard's next step points at `callisto version --dry-run`.
