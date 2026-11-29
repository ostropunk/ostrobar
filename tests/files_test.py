#!/usr/bin/env python3
"""The bar's own files are read with elements/BarFile.qml, which reads a file caught halfway through
a change (git or an editor replacing it) again a moment later instead of giving up on it:

  - no plain FileView reads a file of the bar's folder (Quickshell.shellPath), and none in elements/
    follows a file (watchChanges) unless it's one of the few below, which do their own thing;
  - a BarFile has no onLoadFailed / onFileChanged of its own (BarFile's handle them: use onFailed,
    and `changing` for "after a change").

    python3 tests/files_test.py        (exit 1 on a failure)
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# plain FileViews that follow a file and may: the reason is theirs
ALLOWED = {
    ("elements/Config.qml", "xdgFile"): "your config.json: written in place, its own settle and last-good",
    ("elements/Config.qml", "folderFile"): "the same, in the bar's folder",
    ("elements/Installs.qml", None): "a state file of the bar's own",
    ("elements/PythonPill.qml", None): "a pill.py: restarts the pill, nothing is parsed",
}


def blocks(src, kind):
    """(start, text) of each `kind {` block, braces matched (strings and comments are simple here)."""
    for m in re.finditer(r"\b" + kind + r"\s*\{", src):
        depth, i = 0, m.end() - 1
        while i < len(src):
            if src[i] == "{":
                depth += 1
            elif src[i] == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        yield m.start(), src[m.start():i + 1]


def own_lines(block):
    """The block's own lines (not those of objects inside it): one indent deeper than its first line."""
    lines = block.split("\n")
    if len(lines) < 2:
        return [block]
    first = re.match(r"\s*", lines[1]).group(0)
    return [l for l in lines[1:] if re.match(r"\s*", l).group(0) == first]


def main():
    bad = []
    files = []
    for top in ("elements", "pills"):
        for d, _, fs in os.walk(os.path.join(ROOT, top)):
            files += [os.path.join(d, f) for f in fs if f.endswith(".qml")]
    files += [os.path.join(ROOT, f) for f in ("Bar.qml", "shell.qml")]
    for path in files:
        rel = os.path.relpath(path, ROOT)
        src = open(path, encoding="utf-8").read()
        line = lambda pos: src.count("\n", 0, pos) + 1
        for pos, b in blocks(src, "FileView"):
            if rel == "elements/BarFile.qml":
                continue
            m = re.search(r"\bid:\s*(\w+)", "\n".join(own_lines(b)))
            ident = m.group(1) if m else None
            if (rel, ident) in ALLOWED or (rel, None) in ALLOWED:
                continue
            if "Quickshell.shellPath(" in b:
                bad.append(f"{rel}:{line(pos)}: a file of the bar's folder read with a plain FileView: use BarFile")
            elif rel.startswith("elements/") and re.search(r"watchChanges:\s*true", "\n".join(own_lines(b))):
                bad.append(f"{rel}:{line(pos)}: follows a file with a plain FileView: use BarFile (or list it in tests/files_test.py, with why)")
        for pos, b in blocks(src, "BarFile"):
            if rel == "elements/BarFile.qml":
                continue
            own = "\n".join(own_lines(b))
            for h in ("onLoadFailed", "onFileChanged"):
                if re.search(r"\b" + h + r"\s*:", own):
                    bad.append(f"{rel}:{line(pos)}: a BarFile with its own {h}: BarFile handles it (onFailed / `changing`)")
    for b in bad:
        print(b)
    print(f"{len(files)} files checked, {len(bad)} problem(s)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
