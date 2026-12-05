---
paths:
  - "pills/**"
---

# Working on a pill

The checklist is [make-a-pill.md, "Before you're done"](../../docs/how-to/make-a-pill.md#before-youre-done). In short:

- Everything in `pills/<name>/`. Another pill only through `Share`, never by its receiver's name; it must work without it.
- Its own backend singleton is imported as `qs.pills.<name>`, also from inside the folder.
- Hide with `shown` / `away`, never `visible`. Names the framework owns: [the list](../../docs/reference/framework.md#names-a-pill-cant-use).
- A card pill works as a card and as a panel; `peekStyle` / `fullStyle` are only its default.
- Packages it needs go in `<Name>Config.json` `"dependencies"`; then `python3 devtools/catalog.py`
  and `python3 devtools/docs.py` (its README's generated parts).
- Processes and polling only while a card shows them or the pill is seen (`elements/Seen.qml`).
- Its README says what it does and how to set it up; specs (memory, packages) apart.
- Keyboard and screen reader: `devtools/check-pill.py <name>` reports how it does.
