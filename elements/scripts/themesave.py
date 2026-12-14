#!/usr/bin/env python3
"""Save the theme editor's colours as a theme of yours (⚙ → Theme, pills/settings/ThemeEditor.qml):
  themesave.py '{"name": "Moss", "light": false, "base": "#83c092", "harmony": "triadic", "set": true, "pins": {"error": "#e67e80"}, "colors": {…}}'
writes ~/.config/ostrobar/themes/<scheme>/<dark|light>.json (the scheme: the name in lower case, letters,
digits and "-"), a theme like any other (docs/reference/theme-files.md), and prints one JSON object:
{"ok": true, "theme": "moss/dark"}, or {"ok": false, "why": "name" | "builtin" | "colors"}: no usable
name, the name of one of the bar's own themes (yours would hide it), colours missing or not #rrggbb.
Saving the same name again replaces that variant; the other variant stays. The editor keeps what you
make, unnamed, as "Current" (current/<variant>): the same, by that name.
"""
import json
import os
import re
import sys
from datetime import date
from pathlib import Path
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths  # noqa: E402  (the bar's folders: elements/scripts/paths.py)

HERE = Path(__file__).resolve().parent
KEYS = ("bg", "bgRaised", "bgHigh", "border", "bgSelect", "text", "textSoft", "textDim", "textFaint",
        "red", "orange", "yellow", "green", "aqua", "blue", "purple", "accent", "highlight", "success",
        "warning", "error", "textOnAccent", "buttonText", "buttonHover", "focused", "urgent", "muted")


def scheme_of(name):
    return re.sub(r"-+", "-", re.sub(r"[^a-z0-9]+", "-", name.lower())).strip("-")[:40]


def save(spec, own_dir, bar_dir):
    name = str(spec.get("name") or "").strip()[:60]
    scheme = scheme_of(name)
    if not scheme:
        return {"ok": False, "why": "name"}
    if (bar_dir / scheme).is_dir():
        return {"ok": False, "why": "builtin"}
    colors = spec.get("colors") or {}
    if not all(re.fullmatch(r"#[0-9a-fA-F]{6}", str(colors.get(k, ""))) for k in KEYS):
        return {"ok": False, "why": "colors"}
    light = spec.get("light") is True
    variant = "light" if light else "dark"
    made = {"base": str(spec.get("base", ""))[:7], "harmony": str(spec.get("harmony", ""))[:20]}
    if spec.get("set") is True:
        made["set"] = True
    pins = spec.get("pins")
    if isinstance(pins, dict):
        pins = {k: v.lower() for k, v in pins.items() if k in KEYS and isinstance(v, str) and re.fullmatch(r"#[0-9a-fA-F]{6}", v)}
        if pins:
            made["pins"] = pins
    lines = [f"// {name}: made with ⚙ → Theme's editor ({made['base']}, {made['harmony']}{', set palette' if made.get('set') else ''}, {date.today().isoformat()}).",
             "// Edit it as you like: docs/reference/theme-files.md.",
             "{",
             f"    \"name\": {json.dumps(name, ensure_ascii=False)}, \"variant\": {json.dumps(variant.title())}, \"order\": {2 if light else 1},",
             f"    \"light\": {'true' if light else 'false'},",
             "    \"inherits\": \"base\",",
             f"    \"made\": {json.dumps(made)},",
             "    \"colors\": {"]
    lines += [f"        {json.dumps(k)}: {json.dumps(colors[k].lower())}," for k in KEYS]
    lines[-1] = lines[-1].rstrip(",")
    lines += ["    }", "}", ""]
    path = own_dir / scheme / f"{variant}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".part")
    tmp.write_text("\n".join(lines))
    tmp.replace(path)
    return {"ok": True, "theme": f"{scheme}/{variant}"}


def main():
    config = paths.home("config") / "ostrobar"
    try:
        spec = json.loads(sys.argv[1]) if len(sys.argv) == 2 else None
    except ValueError:
        spec = None
    if not isinstance(spec, dict):
        sys.exit(__doc__)
    print(json.dumps(save(spec, config / "themes", HERE.parents[1] / "themes")))


if __name__ == "__main__":
    main()
