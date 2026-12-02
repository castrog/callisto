---
callisto-cli: minor
---

**`callisto add` starts from what you changed.** Packages changed since their last release are listed first and marked `*`, so a typical changeset is Enter, pick bumps, type a summary.

**Choosing packages**

- Pick by number, range (`1-3`) or package name on one line; Enter keeps the marked ones.
- An exact package name wins over a row number.
- When a listed name cannot be typed, such as one with a space, the list asks for row numbers.
- `init` asks for the product package the same way, and accepts any name `--product-package` accepts.

**Writing the summary**

- A review shows each bump and the summary before anything is written.
- Leave the summary empty to write a longer one in `$VISUAL` or `$EDITOR`.

**Cancelling**

- Esc or Ctrl-C at any `add` or `init` question prints `Cancelled, nothing written.` and exits 130.

**Breaking:** `add` and `init` prompt only when stdin and stderr are terminals and the format is text. Before, a terminal on stdin was enough, so `callisto add 2>log` or `callisto --format json add` opened the wizard; now `add` exits 2 with E214 and `init` with E240. In scripts, pass `--package` and `--summary` to `add`, and `--yes` to `init`.
