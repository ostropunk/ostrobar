#!/usr/bin/env python3
"""Reads about the pills in their own folders.

    packaging/pills.py catalogue    prints JSON about every pill, so that the user can also choose pills that aren't installed:
                                    its package and what that needs, and its title and description in each language
    packaging/pills.py catalogue --without-packages    the same without the packages, for install.sh and Nix, which install every pill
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


def manifest(pill):
    return read(REPO / "pills" / pill / f"{pill[0].upper()}{pill[1:]}Config.json")


def dependencies(pill):
    return manifest(pill).get("dependencies", [])


def translations(pill, key):
    """Returns a text of the pill in each language that has it."""
    files = sorted((REPO / "pills" / pill / "languages").glob("*.json"))
    texts = {file.stem: read(file)["text"].get(key) for file in files}
    return {language: text for language, text in texts.items() if text}


def catalogue(with_packages=True):
    def catalogue_entry(pill):
        manifest_data = manifest(pill)
        # The English text is in the pill's config. The files in languages/ have the translations.
        extras = {name: {"en": description} | translations(pill, f"config.extra.{name}") for name, description in manifest_data.get("extras", {}).items()}
        entry = ({"package": package(pill)} if with_packages else {}) | {"needs": dependencies(pill), "title": translations(pill, "pill_name"),
               "description": translations(pill, "description"), "extras": extras}
        entry |= {"idSetting": manifest_data["idSetting"]} if manifest_data.get("idSetting") else {}
        return entry | ({"serviceText": {"en": manifest_data["serviceText"]} | translations(pill, "config.serviceText")} if manifest_data.get("serviceText") else {})

    return {pill: catalogue_entry(pill) for pill in pills()}


if __name__ == "__main__":
    if sys.argv[1:] == ["list"]:
        print("\n".join(sorted(pills() + list(WITH_THE_BAR))))
    elif sys.argv[1:2] == ["catalogue"] and sys.argv[2:] in ([], ["--without-packages"]):
        json.dump(catalogue(with_packages=sys.argv[2:] != ["--without-packages"]), sys.stdout, ensure_ascii=False)
    else:
        sys.exit(__doc__)
