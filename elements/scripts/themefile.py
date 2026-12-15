"""A theme's file read as the bar reads it (Theme.qml, Catalog.themePath), for the scripts that need a
theme's colours or fonts with no bar to ask:

    import themefile
    t = themefile.load("nord/dark")       # merged over what it inherits (themes/base.json at the end)
    themefile.colour(t, "accent")         # a role → "#rrggbb" (None: no such role)

A theme of your own (~/.config/ostrobar/themes/<name>.json) goes before the bar's of the same name;
load(name, yours=False): the bar's only.
"""
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ostrobar  # noqa: E402  (its JSON reader: loads)
import paths  # noqa: E402  (the bar's folders: elements/scripts/paths.py)

HERE = Path(__file__).resolve().parents[2]         # the bar's folder


def path(name, yours=True):
    own = paths.home("config") / "ostrobar" / "themes" / f"{name}.json"
    return own if yours and own.is_file() else HERE / "themes" / f"{name}.json"


def load(name, yours=True):
    own = ostrobar.loads(path(name, yours).read_text())
    parent = load(own["inherits"], yours) if own.get("inherits") else {}
    out = dict(parent)
    for k, v in own.items():
        out[k] = {**parent[k], **v} if isinstance(v, dict) and isinstance(parent.get(k), dict) else v
    return out


def colour(theme, key, depth=0):
    """As Theme.pick: the role names a palette colour, another role, or is a colour."""
    v = theme.get("colors", {}).get(key)
    if v is None:
        return None
    if v in theme.get("palette", {}):
        return theme["palette"][v]
    if v != key and v in theme.get("colors", {}) and depth < 4:
        return colour(theme, v, depth + 1)
    return v
