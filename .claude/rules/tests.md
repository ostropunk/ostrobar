---
paths:
  - "tests/**"
  - "devtools/**"
  - "commands/**"
---

# tests/, devtools/, commands/

- Each folder has one reader: `commands/` what a user runs, `devtools/` what a developer runs,
  `tests/` what passes or fails. Nothing imports from these three; shared code goes to
  `elements/scripts/` (`tests/structure_test.py`).
- A new check that passes or fails goes into `tests/run.sh`: `quick` if it needs no running bar,
  `vm` if it does. List it in `tests/README.md` too.
- Tests find pills from the bar (`ipc call bar pills`, `lib.sh`'s `pill`), never by fixed positions.
- Hover needs real motion (`glide.py`); a cursor warp only enters and leaves the bar.
- What fools a test: [tests/README.md](../../tests/README.md#things-that-fool-a-test).
