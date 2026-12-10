# ostrobar

A status bar for Hyprland, written in QML for Quickshell, with Python helpers. Pills (widgets) in
`pills/<name>/`, what they share in `elements/`, themes in `themes/`, text in `languages/`.

**The rules are in [docs/developing.md](docs/developing.md#the-rules), the pitfalls below them.**
Read that file before changing code, and keep the rules; this file only points there. Rules for
one part of the tree load from `.claude/rules/` when you work there. Why things are as they are:
[docs/explanation/decisions.md](docs/explanation/decisions.md): don't undo a decision without asking.

The ones most often missed:

- A pill stands alone: never another pill's files, state or backend; shared code goes to `elements/`.
- Nothing visible is a bare number or a fixed colour: `Theme.space()`, `Theme.fs()`, colour roles.
- Every text through `Language.t("<pill>.<key>")` / `tr()`, by key; the words in each pill's `languages/`.
- A fix goes where every pill gets it, with a check in `tests/` that fails if it comes back.
- Never `sed -i` a file of a running bar: it stops the reload. Edit in place.
- The docs change with the code, each kind in its place (Diátaxis); generated parts with
  `python3 devtools/docs.py` and `python3 devtools/catalog.py`.

**Before committing:** `tests/run.sh` (quick, ~10 s; the pre-commit hook in `devtools/git-hooks/`
runs it). **Before a change reaches a running bar:** `tests/run.sh vm` on a test machine, never on
someone's desktop: it restarts the bar and moves the pointer. How to test by hand: [tests/README.md](tests/README.md).
