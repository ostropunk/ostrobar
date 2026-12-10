#!/usr/bin/env python3
"""The privacy page tells the truth (docs/reference/privacy.md):

1. Every server the bar's code contacts is named there. A host in code (comments left out) that the
   page doesn't name fails: a new service gets its line in the page with the code.
2. A coordinate leaves the bar only through Location.outward (your home only to ~200 m with config
   "roundHome"): in QML, a script's place argument ("--from", "--to", "--near", "--at", "--lat") that's
   built straight from .lat / .lon fails, the bar's own place (Location.lat) too: it's often home.
3. Location.outward rounds home, and only home, to one square (node runs it out of Location.qml).
4. ⚙ → Privacy → Forget everything reaches what's kept about you: a pill that keeps a history or
   learns from you (KEEPERS) says so with Privacy.keeps, under its own name; no pill speaks for another.
    python3 tests/privacy_test.py
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PAGE = os.path.join(ROOT, "docs", "reference", "privacy.md")
SKIP_DIRS = {"tests", "docs", "hardware", "node_modules"}
# names in code that aren't servers contacted: XML namespaces, a schema
NOT_CONTACTED = {"www.w3.org", "www.topografix.com", "xml.fmi.fi"}
HOST = re.compile(r"https?://([a-zA-Z0-9.-]+\.[a-z]{2,})")
fails = []


def code_lines(path):
    hash_comment = path.endswith((".py", ".sh"))
    for n, line in enumerate(open(path, encoding="utf-8", errors="replace"), 1):
        s = line.strip()
        if s.startswith("//") or (hash_comment and s.startswith("#")) or s.startswith("*"):
            continue
        if not hash_comment:
            line = re.sub(r"\s//\s.*$", "", line)          # a comment after the code (not in a URL's //)
        yield n, line


def files(exts):
    for top, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in SKIP_DIRS]
        for name in names:
            if name.endswith(exts):
                yield os.path.join(top, name)


page = open(PAGE, encoding="utf-8").read() if os.path.exists(PAGE) else ""
if not page:
    fails.append("docs/reference/privacy.md is missing")

# 1. every host in code is on the page
seen = {}
for path in files((".py", ".qml", ".sh", ".js")):
    in_docstring = False
    for n, line in code_lines(path):
        if path.endswith(".py") and line.count('"""') == 1:
            in_docstring = not in_docstring
            continue
        if in_docstring:
            continue
        for host in HOST.findall(line):
            seen.setdefault(host, f"{os.path.relpath(path, ROOT)}:{n}")
for host, where in sorted(seen.items()):
    if host not in NOT_CONTACTED and host not in page:
        fails.append(f"{where}: {host} isn't named in docs/reference/privacy.md")

# 2. places sent out go through Location.outward
ARG = re.compile(r'"--(from|to|near|at|lat|lon)"\s*,\s*([^,\]]+)')
for path in files((".qml",)):
    rel = os.path.relpath(path, ROOT)
    # names this file sets from Location.outward (const o = Location.outward(…)): their .lat / .lon may go
    rounded = set(re.findall(r"\b(\w+)\s*=\s*Location\.outward\(", open(path, encoding="utf-8").read()))
    for n, line in code_lines(path):
        for flag, value in ARG.findall(line):
            v = value.strip()
            if any(m.group(1) not in rounded for m in re.finditer(r"(\w+)\.(?:lat|lon)\b", v)):
                fails.append(f"{rel}:{n}: --{flag} {v}: a place sent out not through Location.outward")

# 3. the rounding itself
node = """
const fs = require("fs");
const src = fs.readFileSync(process.argv[1], "utf8");
function take(name) {
    const i = src.indexOf("    function " + name + "(");
    return src.slice(i, src.indexOf("\\n    }\\n", i) + 6);
}
const make = new Function("Config", "home", take("isHome") + take("outward") + "return { isHome, outward };");
const home = { lat: 59.334567, lon: 18.071234 };
const on = make({ data: { roundHome: true } }, home), off = make({ data: { roundHome: false } }, home);
const bad = [];
const a = on.outward(home.lat, home.lon), b = on.outward(home.lat + 0.0003, home.lon - 0.0003);
if (a.lat === home.lat || a.lon === home.lon) bad.push("home sent exactly with roundHome");
if (a.lat !== b.lat || a.lon !== b.lon) bad.push("two points at home rounded to different squares");
if (Math.abs(a.lat - home.lat) > 0.0018 || Math.abs(a.lon - home.lon) > 0.0036) bad.push("rounded more than one square away");
const far = on.outward(59.40, 18.20);
if (far.lat !== 59.40 || far.lon !== 18.20) bad.push("a place far from home was rounded");
const exact = off.outward(home.lat, home.lon);
if (exact.lat !== home.lat || exact.lon !== home.lon) bad.push("home rounded without roundHome");
const none = make({ data: { roundHome: true } }, null).outward(1, 2);
if (none.lat !== 1 || none.lon !== 2) bad.push("no home: a place was changed");
console.log(bad.join("\\n"));
"""
r = subprocess.run(["node", "-e", node, os.path.join(ROOT, "elements", "Location.qml")], capture_output=True, text=True)
if r.returncode != 0:
    fails.append("Location.outward didn't run in node: " + r.stderr.strip()[:300])
fails += [f"Location.outward: {x}" for x in r.stdout.splitlines() if x.strip()]

# 4. the pills that keep something about you, each says so (and only for itself)
KEEPERS = {"notification", "launcher", "mail", "departures", "atlas", "weather", "capture", "calendar"}
said = set()
for d in sorted(os.listdir(os.path.join(ROOT, "pills"))):
    folder = os.path.join(ROOT, "pills", d)
    for f in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        if f.endswith(".qml"):
            with open(os.path.join(folder, f), encoding="utf-8") as fh:
                for name in re.findall(r'Privacy\.keeps\("([^"]+)"', fh.read()):
                    if name != d:
                        fails.append(f'pills/{d}/{f}: Privacy.keeps("{name}"): a pill says only what it keeps itself')
                    said.add(d)
for d in sorted(KEEPERS - said):
    fails.append(f"pills/{d}: keeps something about you but doesn't say so (Privacy.keeps): Forget everything misses it")

for f in fails:
    print("FAIL", f)
print("privacy: " + ("ok" if not fails else f"{len(fails)} problem(s)"))
sys.exit(1 if fails else 0)
