#!/usr/bin/env python3
"""Names that shadow each other in QML, silently:

  - a pill declaring a property the framework already has (ButtonPill / CardPill): the pill's own one
    hides the framework's, which then never hears the bar (SignalPill's own `shown`, the launcher's
    `compact`: giveWay couldn't set it);
  - an `id` with the name of a property of the same file's root: inside the file the name means the
    item, not the property (CavaPill's Row `bars`: its bar count became an item, then 0 bars);
  - a root that is an Item declaring one of Item's own properties (`state`, `data`, `children`…):
    the file's one hides Qt's, and Qt's machinery (states, children) works on the wrong thing
    (PythonPill's `state`, NetworkPill's `state`);
  - an `id` with the name of a function of the root: `name(…)` there is the item, and fails
    ("Property 'clock' of object is not a function": the calendar's SystemClock `clock`);
  - a root property and a root function of the same name: one hides the other (SettingsPill's
    `property Item navBack` hid its `navBack()`: the bar's Esc saw no function and left the card).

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


# Qt's own Item properties (QtQuick Item + QtObject): a pill's own one hides them
ITEM_PROPS = {
    "activeFocus", "activeFocusOnTab", "anchors", "antialiasing", "baselineOffset", "children",
    "childrenRect", "clip", "containmentMask", "data", "enabled", "focus", "focusPolicy", "height",
    "implicitHeight", "implicitWidth", "layer", "objectName", "opacity", "palette", "parent",
    "resources", "rotation", "scale", "smooth", "state", "states", "transform", "transformOrigin",
    "transitions", "visible", "visibleChildren", "width", "x", "y", "z",
}
# roots that aren't Items: their names are free
NOT_ITEMS = {"Singleton", "QtObject", "Scope", "Process", "FileView", "PanelWindow", "Variants",
             "Timer", "PersistentProperties", "LazyLoader", "Connections"}
# on purpose: CardPill hands what a pill puts in it to its holder
ITEM_OK = {("elements/CardPill.qml", "data")}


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
        if base not in NOT_ITEMS:
            for name in sorted(mine & ITEM_PROPS):
                if (rel, name) not in ITEM_OK:
                    problems.append(f"{rel}: declares `{name}`, which Qt's Item has already: it hides Qt's")
        # (`property alias card: card` is the item under its own name, on purpose)
        aliased = set(re.findall(r"property\s+alias\s+(\w+)\s*:\s*\1\s*$", src, re.M))
        for name in sorted((set(ID.findall(src)) & mine) - aliased):
            problems.append(f"{rel}: an id `{name}` and a property `{name}`: in this file the name means the item")
        for name in sorted(mine & set(ROOT_FUNC.findall(src))):
            problems.append(f"{rel}: a property `{name}` and a function `{name}()`: one hides the other")
        for name in sorted(set(ID.findall(src)) & set(ROOT_FUNC.findall(src))):
            problems.append(f"{rel}: an id `{name}` and a function `{name}()`: in this file `{name}(…)` calls the item, not the function")
    for p in problems:
        print("FAIL", p)
    print(f"{len(problems)} problem(s)" if problems else "ok   no shadowed names")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
