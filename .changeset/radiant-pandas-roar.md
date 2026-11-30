---
callisto-cli: patch
---

**`pre enter` and `pre exit` stage only their own `pre.json`.** A changesets directory named with glob characters, such as `notes*`, no longer also stages a neighbouring `notes-other/pre.json`.
