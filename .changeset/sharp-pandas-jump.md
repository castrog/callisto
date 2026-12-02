---
callisto-cli: patch
---

**`callisto status | head` and other early-closing pipes no longer fail.** A closed stdout ends the output quietly, and a closed stderr no longer changes how a command exits.

- This holds for every command, `help`, `--help` and `--version` included, in text and JSON.
- A command still fails when it cannot show something you must answer or confirm, such as `add`'s questions or `init`'s review, or cannot write a file such as a changeset.
