"""Who ostrobar is to the outside services it asks (departures, weather): the name and page their
terms want in every request, from ../identity.json. A fork puts its own name and page there
(CONTRIBUTING.md: Forks); OSTROBAR_CONTACT in the environment stands in for the page.

    from identity import identity, user_agent
    name, page = identity()            # ("ostrobar", "https://github.com/ostropunk/ostrobar")
    user_agent("weather")              # "ostrobar-weather (+https://github.com/ostropunk/ostrobar)"

A script run with python -I (no import path) loads it by its file: see departures.py's identity().
"""
import json
import os
import pathlib

FILE = pathlib.Path(__file__).resolve().parent.parent / "identity.json"


def identity():
    """(name, page); the page is "" when there's none (then services that want one stay off)."""
    try:
        d = json.loads(FILE.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        d = {}
    return d.get("name") or "ostrobar", os.environ.get("OSTROBAR_CONTACT") or d.get("url", "")


def user_agent(part, version=""):
    """"<name>-<part>[/version] (+<page>)": an app that names itself and where to reach its makers."""
    name, page = identity()
    return f"{name}-{part}" + (f"/{version}" if version else "") + (f" (+{page})" if page else "")
