#!/usr/bin/env python3
"""Tests for elements/scripts/themesave.py, the theme editor's Save, in a scratch config folder:
  python3 tests/themesave_test.py   (exit 1 on a failure)
- a name → a theme of yours at themes/<scheme>/dark.json that reads as a theme (its colours all there,
  inherits base, its name and variant, how it was made); a light one beside it as light.json;
- the same name again replaces that variant only;
- refused: no letters in the name, the name of one of the bar's own themes, a colour missing or not #rrggbb.
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE / "elements" / "scripts"))
import configtext  # noqa: E402

KEYS = ["bg", "bgRaised", "bgHigh", "border", "bgSelect", "text", "textSoft", "textDim", "textFaint",
        "red", "orange", "yellow", "green", "aqua", "blue", "purple", "accent", "highlight", "success",
        "warning", "error", "textOnAccent", "buttonText", "buttonHover", "focused", "urgent", "muted"]
bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail and not ok else ""))
    bad += not ok


def run(home, spec):
    r = subprocess.run([sys.executable, "-I", str(HERE / "elements/scripts/themesave.py"), json.dumps(spec)],
                       capture_output=True, text=True, env={**os.environ, "XDG_CONFIG_HOME": str(home)})
    return json.loads(r.stdout) if r.stdout.strip() else {"stderr": r.stderr}


def main():
    colors = {k: "#2D353B" for k in KEYS}
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        own = home / "ostrobar/themes"
        out = run(home, {"name": "Moss & Stone", "light": False, "base": "#83c092", "harmony": "triadic", "colors": colors})
        dark = own / "moss-stone/dark.json"
        check("saved: moss-stone/dark", out == {"ok": True, "theme": "moss-stone/dark"} and dark.exists(), json.dumps(out))
        t = configtext.loads(dark.read_text()) if dark.exists() else {}
        check("…reads as a theme: name, variant, inherits base, dark",
              t.get("name") == "Moss & Stone" and t.get("variant") == "Dark" and t.get("inherits") == "base" and t.get("light") is False)
        check("…every colour, as written (lower case)", t.get("colors") == {k: "#2d353b" for k in KEYS})
        check("…how it was made", t.get("made") == {"base": "#83c092", "harmony": "triadic"})
        out = run(home, {"name": "Moss & Stone", "light": True, "colors": colors})
        light = configtext.loads((own / "moss-stone/light.json").read_text()) if (own / "moss-stone/light.json").exists() else {}
        check("a light one beside it: light.json, order 2", out.get("theme") == "moss-stone/light" and light.get("light") is True
              and light.get("order") == 2 and dark.exists())
        run(home, {"name": "moss stone", "light": False, "colors": {**colors, "accent": "#123456"}})
        check("the same name again replaces that variant", configtext.loads(dark.read_text())["colors"]["accent"] == "#123456")
        check("refused: a name without letters", run(home, {"name": " ** ", "colors": colors}) == {"ok": False, "why": "name"})
        check("refused: one of the bar's own themes", run(home, {"name": "Everforest", "colors": colors}) == {"ok": False, "why": "builtin"}
              and not (own / "everforest").exists())
        check("refused: a colour missing", run(home, {"name": "Half", "colors": {"bg": "#000000"}}) == {"ok": False, "why": "colors"})
        check("refused: a colour not #rrggbb", run(home, {"name": "Odd", "colors": {**colors, "bg": "red"}}) == {"ok": False, "why": "colors"})
    print(f"\n{'all passed' if not bad else f'{bad} failed'}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
