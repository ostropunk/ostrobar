#!/usr/bin/env python3
"""`ostrobar fetch` (commands/fetch.py) takes the bar's theme the way the bar does: with no bar running,
config.json's "theme"; a theme of your own (~/.config/ostrobar/themes) found there, before the bar's,
with what it inherits. (With the bar running it asks it: `ipc call theme get`, a theme switched in ⚙.)
    python3 tests/fetch_test.py      (exit 1 on a failure)
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
CODE = r'''
import sys, json
sys.path[:0] = [sys.argv[1] + "/commands", sys.argv[1] + "/elements/scripts"]
import fetch
n = fetch.theme_name()
t = fetch.themefile.load(n)
print(json.dumps({"name": n, "title": t.get("name"), "accent": t.get("colors", {}).get("accent"), "bg": t.get("colors", {}).get("bg")}))
'''
bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail and not ok else ""))
    bad += not ok


with tempfile.TemporaryDirectory() as tmp:
    conf = Path(tmp) / "ostrobar"
    (conf / "themes" / "mine").mkdir(parents=True)
    (conf / "config.json").write_text('{\n    "theme": "mine/dark"\n}\n')
    (conf / "themes" / "mine" / "dark.json").write_text(json.dumps(
        {"name": "Mine", "inherits": "everforest/dark", "colors": {"accent": "#123456"}}))
    env = {**os.environ, "XDG_CONFIG_HOME": tmp, "PATH": "/usr/bin:/bin"}
    env["PATH"] = ":".join(p for p in env["PATH"].split(":") if not (Path(p) / "qs").exists()) or "/nonexistent"
    r = subprocess.run([sys.executable, "-c", CODE, str(HERE)], capture_output=True, text=True, env=env)
    got = json.loads(r.stdout or "{}")
    check("no bar running: config.json's theme", got.get("name") == "mine/dark", r.stdout + r.stderr)
    check("a theme of your own, from your themes folder", got.get("title") == "Mine" and got.get("accent") == "#123456", got)
    check("…with what it inherits from the bar's", bool(got.get("bg")), got)
    # its fonts are looked for too (commands/check.py, the installer): its own and those it inherits
    (conf / "themes" / "mine" / "dark.json").write_text(json.dumps(
        {"name": "Mine", "inherits": "everforest/dark", "font": {"family": "Probe Sans"}}))
    r = subprocess.run([sys.executable, "-c", "import sys; sys.path.insert(0, sys.argv[1]); import needs; "
                        "print(sorted(needs.fonts_of({'theme': 'mine/dark'})), sorted(needs.fonts_of({'theme': 'everforest/dark'})))",
                        str(HERE / "elements/scripts")], capture_output=True, text=True, env=env)
    check("its own font among the fonts needed, and the bar's desktop fonts", "'Probe Sans'" in r.stdout.split("]")[0]
          and "Nerd" in r.stdout.split("]")[0] and "Probe" not in r.stdout.split("]")[1], r.stdout + r.stderr)
print("all passed" if not bad else f"{bad} failed")
sys.exit(1 if bad else 0)
