---
callisto-cli: minor
---

**`init` output is shorter.** It summarizes the workflow it writes in one line instead of printing the file, and shows each note once.

- The summary names the workflow file, the branch it runs on and what it does.
- In an interactive run, the notes come before the write question.
- With `--format json`, the report lists the notes too.
- `init --workflow` in a configured workspace says it wrote the workflow, not that it initialized the configuration.
