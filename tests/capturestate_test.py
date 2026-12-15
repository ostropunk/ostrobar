#!/usr/bin/env python3
"""The state capture.sh writes for the bar (a recording's file, the replays' folder) is JSON whatever
the folder is called: with a " in it the bar couldn't read it, and didn't know it was recording.
Its esc(), run by sh as the script is, and every path in its JSON goes through it.
    python3 tests/capturestate_test.py      (exit 1 on a failure)
"""
import json
import re
import subprocess
import sys
from pathlib import Path

SRC = (Path(__file__).resolve().parent.parent / "pills/capture/scripts/capture.sh").read_text()
bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail != "" and not ok else ""))
    bad += not ok


esc = re.search(r"^esc\(\) \{.*\}$", SRC, re.M).group(0)
for path in ("/home/me/Videos", '/home/me/My "best" clips', "/home/me/back\\slash", "/home/me/åäö 'x' $HOME %s"):
    out = subprocess.run(["sh", "-c", esc + '\nprintf \'{"file": "%s"}\' "$(esc "$1")"', "sh", path],
                         capture_output=True, text=True).stdout
    try:
        got = json.loads(out)["file"]
    except ValueError:
        got = out
    check(path, got == path, got)
raw = [line.strip() for line in SRC.split("\n") if re.search(r'printf .\{|EXTRA=', line)
       and re.search(r'"\$(f|dir)"|\\"\$(f|dir)\\"', re.sub(r'\$\(esc "\$\w+"\)', "", line))]
check("every path in its JSON goes through esc", not raw, raw)
print("all passed" if not bad else f"{bad} failed")
sys.exit(1 if bad else 0)
