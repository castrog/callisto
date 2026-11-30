---
callisto-cli: minor
---

**`callisto add` starts from what you changed**: packages changed since their last release are listed first and marked `*`, so a typical changeset is Enter, pick bumps, type a summary.

**Choosing packages**

- Package lists work as in `git add -i`: printed once and numbered, with names shown in full and nothing redrawn, so any terminal size works.
- You type numbers, ranges (`1-3`) or package names on one line, and Enter keeps the marked ones.
- An exact package name wins over a row number.
- An answer that names nothing in the list is asked again with the reason.
- When a listed name cannot be typed exactly, such as one with a space or comma, the list says to pick by row number and typed names are asked again.
- `init` asks for the product package the same way when several packages build binaries.
- `init` accepts any name `--product-package` accepts, such as `tool` for `cargo/tool`.
- If Callisto cannot tell which packages changed, it warns once and marks none instead of failing.

**Writing the summary**

- Before writing, a review lists each package's bump and the summary.
- Afterwards `add` prints the next step.
- Leave the summary empty to write a longer one, with bullets, in `$VISUAL` or `$EDITOR`.
- If that editor cannot start, `add` warns and asks for the summary inline, keeping your other answers.

**Cancelling**

- Esc or Ctrl-C at any `add` or `init` question cancels: it prints `Cancelled, nothing written.` and exits 130.
- The terminal is restored on cancel.
- A SIGINT sent to Callisto from outside at a question ends it with default signal behaviour; run `reset` if the terminal is left raw.

**Breaking:** `add` and `init` prompt only when stdin and stderr are terminals and the format is text. Before, a terminal on stdin was enough, so `callisto add 2>log` or `callisto --format json add` opened the wizard; now `add` exits 2 with E214 and `init` with E240. Pass `--package` and `--summary` to `add`, and `--yes` to `init`, in scripts.
