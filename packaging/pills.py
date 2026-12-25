#!/usr/bin/env python3
"""Reads about the pills in their own folders.

    packaging/pills.py catalogue    prints JSON about every pill, so that the user can also choose pills that aren't installed:
                                    its package and what that needs, and its title and description in each language
    packaging/pills.py catalogue --built    the same without the packages, for install.sh and Nix, which install every pill
    packaging/pills.py list         prints the pills to install, one on each line: all but the templates
"""
import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
# The settings pill is in the bar's own package. The templates for new pills aren't in any package.
WITH_THE_BAR = ("settings",)
TEMPLATES = ("example", "pythonExample")
BAR = "ostrobar"


def read(path):
    """Reads JSON with // comments. A // inside a string, as in a web address, isn't a comment."""
    text = path.read_text(encoding="utf-8")
    return json.loads(re.sub(r'("(?:\\.|[^"\\])*")|//[^\n]*', lambda m: m[1] or "", text))


def pills():
    """Returns the pills that have a package of their own."""
    names = (folder.name for folder in (REPO / "pills").iterdir() if folder.is_dir())
    return sorted(name for name in names if name not in WITH_THE_BAR + TEMPLATES)


def package(pill):
    return f"{BAR}-{pill.lower()}"


def about(pill):
    return read(REPO / "pills" / pill / f"{pill[0].upper()}{pill[1:]}Config.json")


def needs(pill):
    return about(pill).get("dependencies", [])


def words(pill, key):
    """Returns a text of the pill in each language that has it."""
    files = sorted((REPO / "pills" / pill / "languages").glob("*.json"))
    every = {file.stem: read(file)["text"].get(key) for file in files}
    return {language: text for language, text in every.items() if text}


def catalogue(packaged=True):
    def one(pill):
        its = about(pill)
        # The English text is in the pill's config. The files in languages/ have the translations.
        extras = {name: {"en": says} | words(pill, f"config.extra.{name}") for name, says in its.get("extras", {}).items()}
        out = ({"package": package(pill)} if packaged else {}) | {"needs": needs(pill), "title": words(pill, "pill_name"),
               "description": words(pill, "description"), "extras": extras}
        out |= {"idSetting": its["idSetting"]} if its.get("idSetting") else {}
        return out | ({"serviceText": {"en": its["serviceText"]} | words(pill, "config.serviceText")} if its.get("serviceText") else {})

    return {pill: one(pill) for pill in pills()}


if __name__ == "__main__":
    if sys.argv[1:] == ["list"]:
        print("\n".join(sorted(pills() + list(WITH_THE_BAR))))
    elif sys.argv[1:2] == ["catalogue"] and sys.argv[2:] in ([], ["--built"]):
        json.dump(catalogue(packaged=sys.argv[2:] != ["--built"]), sys.stdout, ensure_ascii=False)
    else:
        sys.exit(__doc__)
