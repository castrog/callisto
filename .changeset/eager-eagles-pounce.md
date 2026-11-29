---
callisto-cli: patch
---

**init always ends with its next steps.** They now print when no workflow was written too, and point at `callisto version --dry-run` to preview the bumps.

- With a workflow, they also say to turn on "Allow GitHub Actions to create and approve pull requests" (Settings -> Actions -> General); without it the release PR job now names that setting when GitHub refuses the PR.
- The `callisto add` wizard's next-step hint points at `callisto version --dry-run` instead of `callisto release --dry-run`.
