#!/usr/bin/env python3
"""The bar's pills, as their own folders have them.

    packaging/pills.py catalogue    a JSON object with every pill, for who chooses among those that aren't installed:
                                    its package, what that needs, and in each language its title, what it is and gives
    packaging/pills.py catalogue --built    the same without packages: every pill is installed with the bar (install.sh, Nix)
    packaging/pills.py list         the pills that are installed, one a line (all but the templates; the settings too)
"""
import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
# In the bar's own package: the settings. Templates for who makes a pill: in none.
WITH_THE_BAR = ("settings",)
TEMPLATES = ("example", "pythonExample")
BAR = "ostrobar"


def read(path):
    """JSON with // comments. (One within a text, as in a web address, isn't one.)"""
    text = path.read_text(encoding="utf-8")
    return json.loads(re.sub(r'("(?:\\.|[^"\\])*")|//[^\n]*', lambda m: m[1] or "", text))


def pills():
    """Those with a package of their own."""
    names = (folder.name for folder in (REPO / "pills").iterdir() if folder.is_dir())
    return sorted(name for name in names if name not in WITH_THE_BAR + TEMPLATES)


def package(pill):
    return f"{BAR}-{pill.lower()}"


def about(pill):
    return read(REPO / "pills" / pill / f"{pill[0].upper()}{pill[1:]}Config.json")


def needs(pill):
    return about(pill).get("dependencies", [])


def words(pill, key):
    """By language."""
    files = sorted((REPO / "pills" / pill / "languages").glob("*.json"))
    every = {file.stem: read(file)["text"].get(key) for file in files}
    return {language: text for language, text in every.items() if text}


def catalogue(packaged=True):
    def one(pill):
        its = about(pill)
        # (the config has the English, where the languages say nothing)
        extras = {name: {"en": says} | words(pill, f"config.extra.{name}") for name, says in its.get("extras", {}).items()}
        out = ({"package": package(pill)} if packaged else {}) | {"needs": needs(pill), "title": words(pill, "pill_name"),
               "about": words(pill, "description"), "extras": extras}
        out |= {"several": its["several"]} if its.get("several") else {}
        return out | ({"gives": {"en": its["service"]} | words(pill, "config.gives")} if its.get("service") else {})

    return {pill: one(pill) for pill in pills()}


if __name__ == "__main__":
    if sys.argv[1:] == ["list"]:
        print("\n".join(sorted(pills() + list(WITH_THE_BAR))))
    elif sys.argv[1:2] == ["catalogue"] and sys.argv[2:] in ([], ["--built"]):
        json.dump(catalogue(packaged=sys.argv[2:] != ["--built"]), sys.stdout, ensure_ascii=False)
    else:
        sys.exit(__doc__)
