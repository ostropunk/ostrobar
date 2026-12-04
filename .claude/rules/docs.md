---
paths:
  - "docs/**"
  - "**/README.md"
  - "README.md"
  - "CONTRIBUTING.md"
---

# Writing the docs

- Each kind in its place ([Diátaxis](https://diataxis.fr)): a setting, command or requirement →
  `docs/reference/` or the pill's README; steps for a task → `docs/how-to/`; how and why →
  `docs/explanation/`; a walk-through → `docs/tutorials/` (try it as written); project rules,
  pitfalls and testing → `docs/developing.md`. A lasting decision → `docs/explanation/decisions.md`.
- What something does and how, apart from its specs (memory, packages, versions).
- No session notes, dates of work or "the user" in the docs; plain words, short sentences.
- Generated parts: `python3 devtools/docs.py`; never edit between its markers by hand.
- `python3 tests/links.py` checks every relative link and heading.
