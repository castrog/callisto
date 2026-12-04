---
callisto-cli: patch
---

**The generated workflow releases pnpm, yarn and Bun workspaces.** The jobs that pack npm packages and refresh lockfiles now install the workspace's package manager, and the pack job installs dependencies from the lockfile first, so `workspace:` ranges resolve in a fresh CI checkout.

- pnpm and Bun use the version `packageManager` or `devEngines.packageManager` pins, else a pinned default; yarn comes from Corepack.

**Action:** If you release a pnpm, yarn or Bun workspace with the generated workflow, delete `.github/workflows/callisto-release.yml` and run `callisto init --workflow` to regenerate it.
