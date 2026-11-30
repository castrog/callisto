---
callisto-cli: minor
---

**`init` prints each note once and summarizes the workflow it writes**

`init` output is shorter: one line about the generated workflow instead of its whole text, and each note shown once.

- `init` names the workflow file, the branch it runs on and what it does, instead of printing the file.
- `init` prints each note once on stderr.
- With `--format json`, the report also lists the notes.
- In an interactive run the notes come before the write question, and a decline keeps them.
- `init --workflow` in an already configured workspace says it wrote the workflow instead of claiming it initialized the configuration.
