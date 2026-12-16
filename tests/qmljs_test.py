#!/usr/bin/env python3
"""JavaScript the bar's QML engine doesn't have: code that runs in node (tests/*_test.js) but throws
in the bar ("TypeError: Property 'matchAll' of object … is not a function"). Every .qml and .js file
the bar loads, comments left out.
    python3 tests/qmljs_test.py      (exit 1 on a find)
Found one: write it the old way (String.matchAll → a RegExp.exec loop: Share.qml's every()).
Also what Qt has but counts wrong (Canvas createImageData, Symbol(): docs/developing.md's pitfalls).
Also a .sort() whose comparison has a few pixels' slack (`Math.abs(…) > n ? … : …`): not consistent,
and Qt's .sort() is C++ std::sort, which can then run for ever (the bar hung on a Tab in ⚙'s theme
editor): sort with CardNavigation.sorted (a merge sort that always ends).
Also a function named like a property's change signal (property pinned, function pinnedChanged):
the file doesn't load, nor anything that uses it. And the bar's Location under an unqualified
`import QtPositioning`, whose own Location type hides it.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MISSING = {
    r"\.matchAll\(": "String.matchAll (QML's JavaScript has none: a RegExp.exec loop)",
    r"\.createImageData\(|(?<![\w.])Symbol\(": "createImageData / Symbol() (Qt counts their bytes out, never in: in the end every allocation collects garbage and the bar stands still: a cleared canvas's getImageData)",
    r"Object\.fromEntries\(": "Object.fromEntries (QML's JavaScript has none: fill an object in a loop)",
    r"\\[pP]\{": "a \\p{…} regex class (QML's JavaScript never matches one, without an error: tell letters by case)",
    r"\+\s*\" %\"": "a percent sign by hand (Units.percent: \"50%\" or \"50 %\" as the bar's language writes it)",
    r"\+\s*\"\s?(min|mm|m/s|km|kHz|GiB|MiB|MB|kB|°C|°F)\b": "a unit by hand (its words in languages/: Units.size / mib, bar.minutes_short, weather.mm …)",
    r"\b[A-Z][A-Za-z]+\.[a-z]\w*\s*(\+=|-=|\+\+|--)": "a backend's count kept by hand (who's looking: SeenBy { key: \"x.card\"; on: root.open } in the pill, Seen.any(\"x.card\") in the backend)",
    r"Qt\.format(Time|Date)\(": "Qt.formatTime/formatDate (the computer's language and a fixed clock: DateTime.time / date / when, which follow the bar's)",
}


def main():
    bad = []
    for top, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("tests", "node_modules")]
        for name in names:
            if not name.endswith((".qml", ".js")):
                continue
            path = os.path.join(top, name)
            for n, line in enumerate(open(path, encoding="utf-8", errors="replace"), 1):
                code = re.sub(r"//.*", "", line)
                for pat, why in MISSING.items():
                    if re.search(pat, code):
                        bad.append(f"{os.path.relpath(path, ROOT)}:{n}: {why}")
    # where the bar keeps files: only elements/Paths.qml reads XDG_*_HOME or Quickshell's state folder
    for top, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("tests", "node_modules")]
        for name in names:
            path = os.path.join(top, name)
            if not name.endswith((".qml", ".js")) or os.path.relpath(path, ROOT) == os.path.join("elements", "Paths.qml"):
                continue
            for n, line in enumerate(open(path, encoding="utf-8", errors="replace"), 1):
                if re.search(r'Quickshell\.env\("XDG_|Quickshell\.statePath\(|"\$HOME/\.(config|cache|local)', re.sub(r"//.*", "", line)):
                    bad.append(f"{os.path.relpath(path, ROOT)}:{n}: a folder built by hand (Paths.state / cache / data / config() / shellState() / runtime)")
    # a .sort() comparison with slack: `.sort(` and, before its call closes, `Math.abs(…) > n ?`
    for top, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("tests", "node_modules")]
        for name in names:
            if not name.endswith((".qml", ".js")):
                continue
            path = os.path.join(top, name)
            src = re.sub(r"//[^\n]*", "", open(path, encoding="utf-8", errors="replace").read())
            for m in re.finditer(r"\.sort\(", src):
                depth, i = 1, m.end()
                while i < len(src) and depth:
                    depth += {"(": 1, ")": -1}.get(src[i], 0); i += 1
                if re.search(r"Math\.abs\([^?]*\)\s*[<>]=?\s*[\d.]+\s*\?", src[m.end():i]):
                    n = src.count("\n", 0, m.start()) + 1
                    bad.append(f"{os.path.relpath(path, ROOT)}:{n}: .sort() with a comparison that has slack (not consistent: Qt's .sort() can run for ever): CardNavigation.sorted")
    # a function named like a property's change signal (property pinned + function pinnedChanged): the
    # whole file fails to load ("Duplicate method name"), and every file that uses it
    for top, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("tests", "node_modules")]
        for name in names:
            if not name.endswith(".qml"):
                continue
            path = os.path.join(top, name)
            src = open(path, encoding="utf-8", errors="replace").read()
            # QtPositioning imported as it is has a Location type that hides the bar's (elements/Location.qml):
            # Location.home there is undefined, Location.setHome "not a function"
            if re.search(r"^import QtPositioning\s*$", src, re.M):
                for m in re.finditer(r"(?<![\w.])Location\.\w", src):
                    n = src.count("\n", 0, m.start()) + 1
                    line = src.splitlines()[n - 1]
                    if not re.match(r"\s*//", line):
                        bad.append(f"{os.path.relpath(path, ROOT)}:{n}: Location under an unqualified `import QtPositioning` is QtPositioning's, not the bar's (import it `as Pos`)")
            # two functions of the same name at a file's top level ("Duplicate method name"): the file
            # doesn't load, nor anything that uses it (Share.ask and a new ask(), 2026-12-12: the bar)
            seen = {}
            for m in re.finditer(r"^\s{4}function\s+(\w+)\s*\(", src, re.M):
                n = src.count("\n", 0, m.start()) + 1
                if m.group(1) in seen:
                    bad.append(f"{os.path.relpath(path, ROOT)}:{n}: function {m.group(1)} twice (also line {seen[m.group(1)]}): \"Duplicate method name\", the file doesn't load")
                seen.setdefault(m.group(1), n)
            props = set(re.findall(r"^\s{4}(?:readonly\s+|required\s+|default\s+)*property\s+\S+\s+(\w+)", src, re.M))
            for m in re.finditer(r"^\s{4}function\s+(\w+)Changed\s*\(", src, re.M):
                if m.group(1) in props:
                    n = src.count("\n", 0, m.start()) + 1
                    bad.append(f"{os.path.relpath(path, ROOT)}:{n}: function {m.group(1)}Changed: the change signal of property {m.group(1)}")
    for b in bad:
        print(b)
    print("JavaScript the QML engine has: " + ("ok" if not bad else f"{len(bad)} use(s) of what it lacks"))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
