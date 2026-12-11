#!/usr/bin/env python3
"""Names that shadow each other in QML, silently:

  - a pill declaring a property the framework already has (ButtonPill / CardPill): the pill's own one
    hides the framework's, which then never hears the bar (SignalPill's own `shown`, the launcher's
    `compact`: giveWay couldn't set it);
  - an `id` with the name of a property of the same file's root: inside the file the name means the
    item, not the property (CavaPill's Row `bars`: its bar count became an item, then 0 bars);
  - an `id` with the name of a function of the root: `name(…)` there is the item, and fails
    ("Property 'clock' of object is not a function": the calendar's SystemClock `clock`).

Fails on either; give the new one another name.
    python3 tests/names_test.py
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# a declaration on the file's root object (4 spaces in)
ROOT_DECL = re.compile(r"^    (?:readonly |required |default )*property\s+\S+\s+(\w+)|^    signal\s+(\w+)", re.M)
ID = re.compile(r"^\s*id:\s*(\w+)\s*(?:;|$)", re.M)
ROOT_FUNC = re.compile(r"^    function\s+(\w+)\s*\(", re.M)
ROOT_TYPE = re.compile(r"^(\w+)\s*\{", re.M)


def declared(src):
    return {a or b for a, b in ROOT_DECL.findall(src)}


def framework():
    out = {}
    for base in ("ButtonPill", "CardPill"):
        with open(os.path.join(ROOT, "elements", base + ".qml"), encoding="utf-8") as f:
            out[base] = declared(f.read())
    return out


def qml_files():
    for top in ("pills", "elements"):
        for d, _, fs in os.walk(os.path.join(ROOT, top)):
            for f in fs:
                if f.endswith(".qml"):
                    yield os.path.join(d, f)


def main():
    fw = framework()
    problems = []
    for path in qml_files():
        rel = os.path.relpath(path, ROOT)
        with open(path, encoding="utf-8") as f:
            src = f.read()
        mine = declared(src)
        m = ROOT_TYPE.search(src)
        base = m.group(1) if m else ""
        if base in fw and rel not in ("elements/ButtonPill.qml", "elements/CardPill.qml"):
            for name in sorted(mine & fw[base]):
                problems.append(f"{rel}: declares `{name}`, which {base} has already: it hides the framework's")
        # (`property alias card: card` is the item under its own name, on purpose)
        aliased = set(re.findall(r"property\s+alias\s+(\w+)\s*:\s*\1\s*$", src, re.M))
        for name in sorted((set(ID.findall(src)) & mine) - aliased):
            problems.append(f"{rel}: an id `{name}` and a property `{name}`: in this file the name means the item")
        for name in sorted(set(ID.findall(src)) & set(ROOT_FUNC.findall(src))):
            problems.append(f"{rel}: an id `{name}` and a function `{name}()`: in this file `{name}(…)` calls the item, not the function")
    for p in problems:
        print("FAIL", p)
    print(f"{len(problems)} problem(s)" if problems else "ok   no shadowed names")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
