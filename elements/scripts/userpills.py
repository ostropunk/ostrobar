#!/usr/bin/env python3
"""Your own pills, from ~/.config/ostrobar/pills/<name>/, made part of the bar.

    userpills.py              link them in, then print what it found (one line of JSON)
    userpills.py --dry-run    only print what it would do

Quickshell only finds a pill's folder as a module (qs.pills.<name>, which its own singletons and
hot reload need) when it's inside the bar's folder and something in the bar imports it. So each
pill of yours is linked in as pills/<name> → ~/.config/ostrobar/pills/<name>, and
userpills/Imports.qml (made here, not in git) imports them all. Rewriting that file makes the bar
reload, and the new pill is there. The links are kept out of `git status` (.git/info/exclude),
and a link whose pill folder is gone is taken away. The bar runs this at start and every few
seconds (elements/UserPills.qml); commands/install.py runs it too.

A pill of yours can't have the name of one of the bar's own: that one is left out and reported.
Output: {"pills": [linked names], "problems": [{text, args, file}], "changed": true|false}
"""
import json
import os
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parents[2]                 # the bar's folder
USER = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "ostrobar" / "pills"
PILLS = HERE / "pills"
IMPORTS = HERE / "userpills" / "Imports.qml"
EXCLUDE = HERE / ".git" / "info" / "exclude"
BEGIN, END = "# ostrobar: your own pills, linked in by the bar (elements/scripts/userpills.py)", "# ostrobar: end of your own pills"


def ours(link):
    """A link in pills/ that this script made: it leads into your pills folder."""
    return link.is_symlink() and os.readlink(link).startswith(str(USER) + "/")


def main():
    dry = "--dry-run" in sys.argv
    problems, linked, python, changed = [], [], [], False
    names = sorted(d.name for d in USER.iterdir() if d.is_dir()) if USER.is_dir() else []
    for name in names:
        folder = USER / name
        if not re.fullmatch(r"[a-z][A-Za-z0-9]*", name):
            problems.append({"text": "Your pill folder \"%1\" needs a name of letters and digits that starts with a small letter (like myPill)",
                             "args": [name], "file": str(folder)})
            continue
        qml = folder / f"{name[0].upper()}{name[1:]}Pill.qml"
        if not qml.is_file() and not (folder / "pill.py").is_file():
            problems.append({"text": "Your pill \"%1\" has no %2 (or pill.py, for a pill in Python)", "args": [name, qml.name], "file": str(folder)})
            continue
        link = PILLS / name
        if link.is_symlink():
            if os.readlink(link) != str(folder):               # a link to somewhere else: ours again
                if not ours(link):
                    problems.append({"text": "Your pill \"%1\" has the same name as one of the bar's: rename your folder",
                                     "args": [name], "file": str(folder)})
                    continue
                changed = True
                if not dry:
                    link.unlink()
                    link.symlink_to(folder)
        elif link.exists():
            problems.append({"text": "Your pill \"%1\" has the same name as one of the bar's: rename your folder",
                             "args": [name], "file": str(folder)})
            continue
        else:
            changed = True
            if not dry:
                link.symlink_to(folder)
        linked.append(name)
        if not qml.is_file():
            python.append(name)

    # links of ours whose pill folder is gone (removed or renamed)
    for link in PILLS.iterdir():
        if ours(link) and link.name not in linked:
            changed = True
            if not dry:
                link.unlink()

    imports = ("// Made by the bar (elements/scripts/userpills.py): your own pills, from ~/.config/ostrobar/pills,\n"
               "// so Quickshell finds them. Not in git, and rewritten when they change: don't edit.\n"
               "import QtQuick\n" + "".join(f"import qs.pills.{n}\n" for n in linked if n not in python)
               # pills in Python have no QML module to import; named here so a new one reloads the bar too
               + "".join(f"// in Python: {n}\n" for n in python) + "QtObject {}\n")
    if not IMPORTS.exists() or IMPORTS.read_text() != imports:
        changed = True
        if not dry:
            with open(IMPORTS, "w") as f:                       # in place: the bar's watcher keeps the file
                f.write(imports)

    # the links stay out of `git status` in a clone (this machine only, never committed)
    if EXCLUDE.parent.is_dir():
        text = EXCLUDE.read_text() if EXCLUDE.exists() else ""
        lines = text.splitlines()
        if BEGIN in lines and END in lines:
            lines = lines[:lines.index(BEGIN)] + lines[lines.index(END) + 1:]
        block = [BEGIN] + [f"/pills/{n}" for n in linked] + [END] if linked else []
        new = "\n".join([l for l in lines] + block) + "\n" if lines or block else ""
        if new != text and not dry:
            EXCLUDE.write_text(new)

    print(json.dumps({"pills": linked, "problems": problems, "changed": changed}, ensure_ascii=False))


if __name__ == "__main__":
    main()
