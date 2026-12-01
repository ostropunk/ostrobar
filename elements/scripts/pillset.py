#!/usr/bin/env python3
"""The pills that are there, made part of the bar: the bar's own (pills/<name>/) and yours
(~/.config/ostrobar/pills/<name>/).

    pillset.py              link yours in, write the import list, then print what it found (one line of JSON)
    pillset.py --dry-run    only print what it would do
    pillset.py --tidy       (a slim install, at the bar's start) take away the bar's pill folders no layout
                            names any more, and say which packages only they wanted (to ask: remove?)

Quickshell only finds a pill's folder as a module (qs.pills.<name>, which its own singletons and
hot reload need) when it's inside the bar's folder and something in the bar imports it. An install
holds only the pills its config uses (a sparse checkout), so the bar can't import a fixed list: a
folder imported by name that isn't there stops the whole bar. So pillset/Imports.qml (made here,
not in git) imports every pill folder present, and each pill of yours is linked in as
pills/<name> → ~/.config/ostrobar/pills/<name>. Rewriting that file makes the bar reload, and a
pill that came or went is in or out. Your links are kept out of `git status` (.git/info/exclude),
and a link whose pill folder is gone is taken away. The bar runs this at start and every few
seconds (elements/Pillset.qml); commands/install.py runs it too.

A pill of yours can't have the name of one of the bar's own: that one is left out and reported.
Output: {"present": [every pill folder there], "pills": [your linked names],
         "problems": [{text, args, file}], "changed": true|false, "created": true|false}
"""
import json
import os
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parents[2]                 # the bar's folder
USER = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "ostrobar" / "pills"
PILLS = HERE / "pills"
IMPORTS = HERE / "pillset" / "Imports.qml"
OLD_IMPORTS = HERE / "userpills" / "Imports.qml"            # before 2026-12: only your own pills
EXCLUDE = HERE / ".git" / "info" / "exclude"
BEGIN, END = "# ostrobar: your own pills, linked in by the bar (elements/scripts/pillset.py)", "# ostrobar: end of your own pills"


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

    # the bar's own pill folders that are there (an install has only the ones its config uses)
    own = sorted(d.name for d in PILLS.iterdir() if d.is_dir() and not d.is_symlink()) if PILLS.is_dir() else []
    own_qml = [n for n in own if (PILLS / n / f"{n[0].upper()}{n[1:]}Pill.qml").is_file()]
    own_python = [n for n in own if n not in own_qml and (PILLS / n / "pill.py").is_file()]
    imports = ("// Made by the bar (elements/scripts/pillset.py): every pill folder that's there, so Quickshell\n"
               "// finds them. Not in git, and rewritten when they change: don't edit.\n"
               "import QtQuick\n" + "".join(f"import qs.pills.{n}\n" for n in own_qml)
               + "// your own (~/.config/ostrobar/pills)\n"
               + "".join(f"import qs.pills.{n}\n" for n in linked if n not in python)
               # pills in Python have no QML module to import; named here so a new one reloads the bar too
               + "".join(f"// in Python: {n}\n" for n in own_python + python) + "QtObject {}\n")
    created = not IMPORTS.exists()                  # (Quickshell doesn't watch a file it didn't see: the bar reloads itself)
    if created or IMPORTS.read_text() != imports:
        changed = True
        if not dry:
            with open(IMPORTS, "w") as f:                       # in place: the bar's watcher keeps the file
                f.write(imports)
    if OLD_IMPORTS.exists() and not dry:                        # the old list, nothing imports it any more
        OLD_IMPORTS.unlink()
        try:
            OLD_IMPORTS.parent.rmdir()
        except OSError:
            pass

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

    print(json.dumps({"present": own_qml + own_python + linked, "pills": linked, "problems": problems, "changed": changed,
                      "created": created and not dry}, ensure_ascii=False))


CORE = ("settings", "configCheck")              # in every install (devtools/catalog.py)


def tidy(dry):
    """A slim install (a sparse checkout) holds only the pills its config uses: a pill no layout names
    any more ("bar", "monitors", the modes' bars) has its folder taken away, at the bar's start, never
    while it runs (a quick undo keeps it). A full checkout (a developer's, yours by choice) is left whole.
    Packages: the ones the installer put there for the pills that went (needs.installed_by_us), that
    nothing left needs and are still installed, to ask about (never removed here).
    Output: {"removed": [names], "packages": [names], "slim": true|false}"""
    import subprocess
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import needs
    git = ["git", "-C", str(HERE)]
    r = subprocess.run(git + ["config", "--bool", "core.sparseCheckout"], capture_output=True, text=True)
    if r.stdout.strip() != "true":
        print(json.dumps({"removed": [], "packages": [], "slim": False}))
        return
    config = needs.load_config()
    used = set(needs.used_pills(config))
    own = sorted(d.name for d in PILLS.iterdir() if d.is_dir() and not d.is_symlink()) if PILLS.is_dir() else []
    unused = [n for n in own if n not in used and n not in CORE]
    # a pill renamed upstream that your config still names by its old name: the new one fetched now, so it's
    # there when you change the name (the ⚠ says so)
    cat = needs.catalog()
    named = needs.names_in([config.get("bar"), config.get("monitors"),
                            [m.get("bar") for m in (config.get("modes") or {}).values() if isinstance(m, dict)]],
                           {old for e in cat.values() for old in e.get("renamedFrom", [])})
    renamed = sorted({n for old in named for n, e in cat.items() if old in e.get("renamedFrom", [])
                      and not (PILLS / n).is_dir()})
    if renamed and not dry:
        subprocess.run(git + ["sparse-checkout", "add"] + [f"pills/{n}" for n in renamed], capture_output=True)
    unused = [n for n in unused if n not in renamed]
    if unused and not dry:
        sets = subprocess.run(git + ["sparse-checkout", "list"], capture_output=True, text=True).stdout.split()
        keep = [d for d in sets if d.rstrip("/") not in {f"pills/{n}" for n in unused}]
        r = subprocess.run(git + ["sparse-checkout", "set"] + keep, capture_output=True, text=True)
        if r.returncode != 0:
            print(r.stderr.strip(), file=sys.stderr)
            unused = []
    left = [n for n in own if n not in unused]
    needed = needs.needed(config, left)
    gone = {f"pill {n}" for n in unused} | {f"pill {n}" for n in needs.installed_by_us_pills() if not (PILLS / n).is_dir()}
    offer = [p for p, who in needs.installed_by_us().items()
             if p not in needed and who and all(w in gone for w in who)]
    if offer and needs.shutil.which("pacman"):            # only the ones still installed
        missing = set(subprocess.run(["pacman", "-T", *offer], capture_output=True, text=True).stdout.split())
        offer = [p for p in offer if p not in missing]
    print(json.dumps({"removed": unused, "packages": sorted(offer), "slim": True}))


if __name__ == "__main__":
    if "--tidy" in sys.argv:
        tidy("--dry-run" in sys.argv)
    else:
        main()
