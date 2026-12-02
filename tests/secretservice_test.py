#!/usr/bin/env python3
"""The keyring goes through one element (elements/scripts/secretservice.py), so no pill waits on it for good.

1. No code outside that element runs `secret-tool lookup` (it waits for a locked keyring's unlock prompt
   for good). Text another program runs is the exception: vdirsyncer's and aerc's configs (the setups).
2. The element, against a fake secret-tool: `has` answers from `search --all` and never calls lookup;
   `get` gives up on a lookup that hangs, after its wait.
    python3 tests/secretservice_test.py
"""
import os
import re
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ELEMENT = os.path.join(ROOT, "elements", "scripts", "secretservice.py")
LOOKUP = re.compile(r'secret-tool["\',\s]+lookup')
# config text for another program, which runs it itself (vdirsyncer's password.fetch, aerc's account)
# (the file, a piece of that line)
ALLOWED = {("pills/calendar/scripts/setup.py", '.fetch = ["command", "secret-tool"'),
           ("pills/mail/scripts/setup.py", 'lookup = f"secret-tool lookup')}
fails = []


def check(ok, what):
    if not ok:
        fails.append(what)


for d, dirs, fs in os.walk(ROOT):
    dirs[:] = [x for x in dirs if x not in (".git", "__pycache__", "docs", "tests", "tmp", ".claude")]
    for f in fs:
        if not f.endswith((".py", ".qml", ".js", ".sh")):
            continue
        p = os.path.join(d, f)
        rel = os.path.relpath(p, ROOT)
        if p == ELEMENT:
            continue
        for n, line in enumerate(open(p, encoding="utf-8", errors="replace"), 1):
            code = line.split("#")[0] if f.endswith((".py", ".sh")) else line.split("//")[0]
            if LOOKUP.search(code) and not any(rel == a and piece in line for a, piece in ALLOWED):
                fails.append(f"{rel}:{n}: secret-tool lookup outside elements/scripts/secretservice.py")

# a fake secret-tool: search lists one item for service "there"; lookup hangs; every call written down
with tempfile.TemporaryDirectory() as tmp:
    log = os.path.join(tmp, "calls")
    fake = os.path.join(tmp, "secret-tool")
    with open(fake, "w") as fh:
        fh.write(f'#!/bin/sh\necho "$@" >> {log}\n'
                 'case "$1 $4" in\n'
                 '  "search there") echo "[/1]"; echo "label = x" ;;\n'
                 '  lookup*) exec sleep 30 ;;\n'
                 'esac\n')
    os.chmod(fake, 0o755)
    env = dict(os.environ, PATH=tmp + os.pathsep + os.environ["PATH"])

    def run(*args):
        t = time.monotonic()
        r = subprocess.run([sys.executable, "-I", ELEMENT, *args], env=env, capture_output=True, text=True, timeout=20)
        return r.returncode, r.stdout, time.monotonic() - t

    check(run("has", "there", "default")[0] == 0, "has: a stored item not found")
    check(run("has", "nothing", "default")[0] == 1, "has: found an item that isn't there")
    calls = open(log).read() if os.path.exists(log) else ""
    check("lookup" not in calls, "has: called lookup (it may wait for an unlock prompt for good)")
    code, out, took = run("get", "there", "default", "1")
    check(code == 1 and out == "" and took < 5, f"get: a hanging lookup not given up after its wait ({took:.1f} s)")

for f in fails:
    print("FAIL", f)
print("secretservice: ok" if not fails else f"{len(fails)} failures")
sys.exit(1 if fails else 0)
