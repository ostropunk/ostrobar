---
name: new-pill
description: Make a new ostrobar pill, or check one before it's done. Use when asked to create, add or build a pill (a widget on the bar), or to review a pill against the project's rules.
---

# A new pill

The docs hold the how; this is the order to go through them in. Read each linked part when you
reach its step instead of relying on memory.

1. **Name and shape.** camelCase name (a QML module name: no dashes), folder `pills/<name>/`,
   files `<Name>Pill.qml` and `<Name>Config.json` ([pills/example/README.md](../../../pills/example/README.md)).
   Button or card? A Python pill instead? ([make-a-pill.md](../../../docs/how-to/make-a-pill.md),
   [python-pill.md](../../../docs/how-to/python-pill.md)). Check the name isn't taken by another pill.
2. **Start from `pills/example/`**, renamed. A backend singleton (data, processes, IPC) in the same folder
   if it needs one, imported as `qs.pills.<name>`.
3. **Build it from the elements** (`elements/`, [framework.md](../../../docs/reference/framework.md)): Chip,
   IconButton, CardList/CardRow… give keyboard and screen reader for free. Sizes, colours and icons
   from `Theme`, text through `Language.t()` (a plural: a key with `count`). A card works as a card and as a panel.
4. **What it needs**: packages in `"dependencies"`, settings with defaults in `<Name>Config.json`; a
   setup script if it needs an account or a password (secrets to the keyring only).
5. **Generated parts and translations**: `python3 devtools/catalog.py`, `python3 devtools/docs.py`,
   Swedish in `languages/sv.json` (`python3 devtools/language-check.py`).
6. **Its README** in the folder: what it does, how to set it up; requirements are generated.
7. **Check it**: go through [Before you're done](../../../docs/how-to/make-a-pill.md#before-youre-done),
   then `tests/run.sh`; with the bar running in the test VM: `devtools/check-pill.py <name>`,
   `tests/hotreload_test.sh <name>`, a light and a dark theme, both ends of the ⚙ sizes, Super+B.
8. Report what was checked and what wasn't (what only a person can see: colours, wording).
