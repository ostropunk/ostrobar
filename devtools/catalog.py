#!/usr/bin/env python3
"""pills/catalog.json: every pill the bar has, whether this install holds its folder or not.

An install holds only the pills its config uses (a sparse checkout: docs/explanation/architecture.md),
so what's in pills/ isn't everything there is. The catalog is: it's committed, and as a file
directly in pills/ every install has it. Settings → Pills and the load check read it to tell a pill
that isn't downloaded from a name that's wrong, and to offer the ones you could add.

Per pill: its description (the README's first paragraph, in English), its line in the installer
(the first sentence of <Name>Config.json's comment: "about"), the packages it needs and its set-up
script (<Name>Config.json; "byTheBar": placed by the bar itself; "renamedFrom": its old names), the
names of its settings,
whether it's in Python, whether every install has it (core), whether it's a template, and its size
(tracked files, kB, rounded up to 10 so it seldom changes).

    python3 devtools/catalog.py          write it
    python3 devtools/catalog.py --check  only say whether it's out of date (exit 1), for a test
"""
import json
import math
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "elements" / "scripts"))
from needs import parse  # noqa: E402  (JSON with // comments, as the bar reads it)

PILLS = ROOT / "pills"
OUT = PILLS / "catalog.json"
CORE = ("settings", "configCheck")              # in every install (decision 0a)
TEMPLATES = ("example", "pythonExample")


def description(pill):
    """The README's first paragraph after its heading, as one line."""
    readme = pill / "README.md"
    if not readme.is_file():
        return ""
    para = []
    for line in readme.read_text().splitlines():
        s = line.strip()
        if s.startswith("#"):
            if para:
                break
            continue
        if not s:
            if para:
                break
            continue
        para.append(s)
    return " ".join(para)


def about(conf):
    """The first sentence of <Name>Config.json's top comment ("MailPill: unread count; …" → after the
    colon): what the installer shows beside the pill (commands/install.py describe; translated there)."""
    if not conf:
        return ""
    lines = conf.read_text().splitlines()
    head = lines[:next((i for i, l in enumerate(lines) if not l.strip().startswith("//")), len(lines))]
    text = " ".join(l.strip().lstrip("/ ") for l in head).split(": ", 1)[-1] + " "
    return text[:text.index(". ") + 1] if ". " in text else text.strip()


def words(pill):
    """Its name and description in each language its languages/ has them ("pill_name", "description"):
    ⚙ → More pills shows them for a pill this install doesn't hold too. {code: {name, description}}"""
    out = {}
    for f in sorted((pill / "languages").glob("*.json")):
        text = parse(f).get("text") or {}
        mine = {k: text[w] for k, w in (("name", "pill_name"), ("description", "description"))
                if isinstance(text.get(w), str) and text[w]}
        if mine:
            out[f.stem] = mine
    return out


def size_kb(pill):
    """The pill's tracked files (what a download fetches), in kB rounded up to 10."""
    r = subprocess.run(["git", "-C", str(ROOT), "ls-files", "-z", "--", f"pills/{pill.name}"],
                       capture_output=True, text=True)
    files = [ROOT / f for f in r.stdout.split("\0") if f] if r.returncode == 0 else \
        [f for f in pill.rglob("*") if f.is_file()]
    total = sum(f.stat().st_size for f in files if f.is_file())
    return max(10, math.ceil(total / 10240) * 10)


def entry(pill):
    name = pill.name
    conf = list(pill.glob("*Config.json"))
    c = parse(conf[0]) if conf else {}
    qml = pill / f"{name[0].upper()}{name[1:]}Pill.qml"
    out = {
        "description": description(pill),
        "about": about(conf[0] if conf else None),
        "dependencies": c.get("dependencies", []),
        "settings": sorted(c.get("settings", {})),
        "kB": size_kb(pill),
    }
    if words(pill):
        out["words"] = words(pill)
    if c.get("setup"):
        out["setup"] = c["setup"]
    if c.get("service"):
        out["service"] = c["service"]          # what it gives kept without the pill (config.json "services")
    if c.get("extras"):
        out["extras"] = c["extras"]            # what it gives others, opt-in (config.json "extras")
    if c.get("byTheBar"):
        out["byTheBar"] = True
    if c.get("renamedFrom"):
        out["renamedFrom"] = list(c["renamedFrom"])
    if not qml.is_file() and (pill / "pill.py").is_file():
        out["python"] = True
    if name in CORE:
        out["core"] = True
    if name in TEMPLATES:
        out["template"] = True
    return out


def build():
    pills = sorted(p for p in PILLS.iterdir()
                   if p.is_dir() and not p.is_symlink() and re.fullmatch(r"[a-z][A-Za-z0-9]*", p.name))
    return ("// Made by devtools/catalog.py from each pill's folder: don't edit, run it again.\n"
            + json.dumps({p.name: entry(p) for p in pills}, ensure_ascii=False, indent=1) + "\n")


def main():
    text = build()
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text() != text:
            print("pills/catalog.json is out of date: python3 devtools/catalog.py")
            sys.exit(1)
        print("pills/catalog.json is up to date")
        return
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
