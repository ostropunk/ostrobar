#!/usr/bin/env python3
"""Each folder has one kind of reader (docs/developing.md, the rules): commands/ is what a user runs,
devtools/ what someone working on ostrobar runs, tests/ what passes or fails. Nothing outside them
imports from or runs code in those three; shared code goes into elements/ (elements/scripts/).

Fails on code (not comments or docstrings) naming a file in commands/, devtools/ or tests/, or
putting one of them on Python's import path, from anywhere else. The installer is the exception:
the bar runs it for you (⚙, the app watcher), as you would.
Also: no file imports Quickshell.Hyprland without using it, and no pill makes a text field of its own.
    python3 tests/structure_test.py
"""
import ast
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APART = ("commands", "devtools", "tests")
# a file in one of them named in code, or one of them put on Python's import path
PATH = re.compile(r'(?:commands|devtools|tests)/[\w.-]+\.(?:py|sh)|sys\.path\.insert\([^\n]*["\'](?:commands|devtools|tests)["\']')
# what the bar runs on your behalf, the same as you would: the installer (⚙, the app watcher)
ALLOWED = {"commands/install.py"}


def files():
    for d, dirs, fs in os.walk(ROOT):
        rel = os.path.relpath(d, ROOT)
        dirs[:] = [x for x in dirs if x not in (".git", "__pycache__", "docs", "languages") and not (rel == "." and x in APART)]
        for f in fs:
            if f.endswith((".py", ".qml", ".js", ".sh")):
                yield os.path.join(d, f)


def prose_lines(path, src):
    """a Python file's docstring lines: words about the folders, not code using them"""
    if not path.endswith(".py"):
        return set()
    lines = set()
    for node in ast.walk(ast.parse(src)):
        if isinstance(node, (ast.Module, ast.FunctionDef, ast.ClassDef, ast.AsyncFunctionDef)) and ast.get_docstring(node) is not None:
            d = node.body[0]
            lines.update(range(d.lineno, d.end_lineno + 1))
    return lines


def code(path, line):
    """the line without its comment"""
    if path.endswith((".qml", ".js")):
        return line.split("//")[0]
    return "" if line.lstrip().startswith("#") else line.split("  #")[0]


def main():
    bad = []
    for path in files():
        src = open(path, encoding="utf-8", errors="replace").read()
        skip = prose_lines(path, src)
        for n, line in enumerate(src.split("\n"), 1):
            if n in skip:
                continue
            if re.search(r"\b(?:tr|Language\.t|Language\.n|pill\.t)\(", line):
                continue            # text telling you what to run: for you, not code
            for m in PATH.finditer(code(path, line)):
                if m.group(0) not in ALLOWED:
                    bad.append(f"{os.path.relpath(path, ROOT)}:{n}: {m.group(0)}")
    for b in bad:
        print(b)
    print("one reader per folder: " + ("ok" if not bad else f"{len(bad)} path(s) into commands/, devtools/ or tests/"))
    # the XDG folders: only elements/scripts/paths.py reads them (elements/Paths.qml on the QML side)
    xdg = []
    for path in files():
        rel = os.path.relpath(path, ROOT)
        if not path.endswith(".py") or rel == os.path.join("elements", "scripts", "paths.py") or rel.startswith("tests" + os.sep):
            continue
        src = open(path, encoding="utf-8", errors="replace").read()
        skip = prose_lines(path, src)
        for n, line in enumerate(src.split("\n"), 1):
            if n not in skip and re.search(r'environ(?:\.get\(|\[)"XDG_(CONFIG|CACHE|DATA|STATE)_HOME|environ(?:\.get\(|\[)"XDG_RUNTIME_DIR', code(path, line)):
                xdg.append(f"{rel}:{n}: an XDG folder read by hand (elements/scripts/paths.py)")
    for b in xdg:
        print(b)
    print("XDG folders from paths.py: " + ("ok" if not xdg else f"{len(xdg)} read by hand"))
    # requests to outside services: only elements/scripts/web.py makes them (it names the app in each);
    # and a shared module is imported, never loaded by its file (a script puts elements/scripts on its path)
    asked = []
    for path in files():
        rel = os.path.relpath(path, ROOT)
        if not path.endswith(".py") or rel == os.path.join("elements", "scripts", "web.py") or rel.startswith("tests" + os.sep):
            continue
        src = open(path, encoding="utf-8", errors="replace").read()
        skip = prose_lines(path, src)
        for n, line in enumerate(src.split("\n"), 1):
            if n in skip:
                continue
            if re.search(r"urllib\.request|http\.client|import requests", code(path, line)):
                asked.append(f"{rel}:{n}: a request of its own (elements/scripts/web.py)")
            if "spec_from_file_location(" in code(path, line) and "provider_" not in line:
                asked.append(f"{rel}:{n}: a module loaded by its file (import it)")
    for b in asked:
        print(b)
    print("requests through web.py: " + ("ok" if not asked else f"{len(asked)} of its own"))
    # a pill's text field is elements/TextBox.qml (settings': SettingsField.qml), not one made by hand: those
    # drifted apart (Enter acting twice, a click beside the text doing nothing). The ones there are:
    own_fields = {"pills/launcher/LauncherPill.qml", "pills/notification/NotifCard.qml", "pills/settings/SettingsField.qml",
                  "pills/settings/LookPage.qml", "pills/settings/PillSetting.qml", "pills/settings/FullThemePage.qml", "pills/settings/DateTimePage.qml"}
    fields = []
    for path in files():
        rel = os.path.relpath(path, ROOT)
        if rel.startswith("pills" + os.sep) and path.endswith(".qml") and rel not in own_fields:
            for n, line in enumerate(open(path, encoding="utf-8", errors="replace").read().split("\n"), 1):
                if re.search(r"\bTextInput \{", code(path, line)):
                    fields.append(f"{rel}:{n}: a text field of its own (elements/TextBox.qml)")
    for b in fields:
        print(b)
    print("text fields from TextBox: " + ("ok" if not fields else f"{len(fields)} made by hand"))
    # an import nothing in the file uses: it says the file talks to Hyprland when it doesn't
    unused = []
    for path in files():
        if path.endswith(".qml"):
            src = "\n".join(code(path, line) for line in open(path, encoding="utf-8", errors="replace").read().split("\n"))
            rest, n = re.subn(r"(?m)^import Quickshell\.Hyprland.*$", "", src)
            if n and not re.search(r"\bHyprland|\bGlobalShortcut\b", rest):
                unused.append(os.path.relpath(path, ROOT))
    for b in unused:
        print(f"{b}: imports Quickshell.Hyprland, uses nothing of it")
    print("no unused Hyprland import: " + ("ok" if not unused else f"{len(unused)}"))
    return 1 if bad or xdg or asked or unused or fields else 0


if __name__ == "__main__":
    sys.exit(main())
