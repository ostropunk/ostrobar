#!/usr/bin/env python3
"""The keyring goes through one element (elements/scripts/secretservice.py), so no pill waits on it for good.

1. No code outside that element runs secret-tool, or reads the Secret Service (busctl) itself: a lookup
   or a store waits for a locked keyring's unlock prompt for good. Text another program runs is the exception: vdirsyncer's and aerc's configs (the setups).
2. The element, against a fake secret-tool and busctl: `has` answers from SearchItems (busctl), never
   from secret-tool (whose search fetches the secrets: KeePassXC tells you each time); `get` gives up on
   a lookup that hangs, after its wait.
3. Your places (elements/scripts/privateplace.py), against a fake keyring: in and out again, config.json's
   text saying "keyring" instead of the coordinates; without a keyring, the place in the text;
   "location": "home" is your home.
    python3 tests/secretservice_test.py
"""
import ast
import os
import re
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ELEMENT = os.path.join(ROOT, "elements", "scripts", "secretservice.py")
LOOKUP = re.compile(r'secret-tool["\',\s]+(?:lookup|store|clear|search)|["\']org\.freedesktop\.[Ss]ecret')
# config text for another program, which runs it itself (vdirsyncer's password.fetch, aerc's account)
# (the file, a piece of that line)
ALLOWED = {("pills/calendar/scripts/setup.py", '.fetch = ["command", "secret-tool"'),
           ("pills/mail/scripts/setup.py", 'lookup = f"secret-tool lookup'),
           # is there a keyring at all (running, or D-Bus can start it)
           ("elements/scripts/needs.py", '"org.freedesktop.secrets"')}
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
        src = open(p, encoding="utf-8", errors="replace").read()
        prose = set()       # (a Python file's docstrings: words about it)
        for node in ast.walk(ast.parse(src)) if f.endswith(".py") else []:
            if isinstance(node, (ast.Module, ast.FunctionDef, ast.ClassDef)) and ast.get_docstring(node) is not None:
                prose.update(range(node.body[0].lineno, node.body[0].end_lineno + 1))
        for n, line in enumerate(src.split("\n"), 1):
            if n in prose:
                continue
            code = line.split("#")[0] if f.endswith((".py", ".sh")) else line.split("//")[0]
            if LOOKUP.search(code) and not any(rel == a and piece in line for a, piece in ALLOWED):
                fails.append(f"{rel}:{n}: the keyring asked by hand, not through elements/scripts/secretservice.py")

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
    # a fake busctl: SearchItems finds one item for service "there" (its arguments: … service S account A)
    with open(os.path.join(tmp, "busctl"), "w") as fh:
        fh.write(f'#!/bin/sh\necho "busctl $@" >> {log}\n'
                 # (two keyrings: what "Locked" says of the second is in the file "locked")
                 'case "$2 $6" in\n'
                 '  "get-property Collections") echo \'ao 2 "/c/session" "/c/login"\'; exit ;;\n'
                 f'  "get-property Locked") [ "$4" = /c/session ] && echo "b true" || cat {tmp}/locked; exit ;;\n'
                 'esac\n'
                 'case "$6 ${10}" in\n'
                 '  "SearchItems there") echo \'aoao 1 "/org/freedesktop/secrets/collection/login/1" 0\' ;;\n'
                 '  *) echo "aoao 0 0" ;;\n'
                 'esac\n')
    os.chmod(os.path.join(tmp, "busctl"), 0o755)
    env = dict(os.environ, PATH=tmp + os.pathsep + os.environ["PATH"])

    def run(*args):
        t = time.monotonic()
        r = subprocess.run([sys.executable, "-I", ELEMENT, *args], env=env, capture_output=True, text=True, timeout=20)
        return r.returncode, r.stdout, time.monotonic() - t

    check(run("has", "there", "default")[0] == 0, "has: a stored item not found")
    check(run("has", "nothing", "default")[0] == 1, "has: found an item that isn't there")
    calls = open(log).read() if os.path.exists(log) else ""
    check("lookup" not in calls, "has: called lookup (it may wait for an unlock prompt for good)")
    check("SearchItems" in calls and not any(l.startswith("search") for l in calls.splitlines()),
          "has: asked secret-tool search (it fetches the secrets), not SearchItems")
    code, out, took = run("get", "there", "default", "1")
    check(code == 1 and out == "" and took < 5, f"get: a hanging lookup not given up after its wait ({took:.1f} s)")

    # unlocked(): some keyring is open; and it never asks for a secret
    ask = [sys.executable, "-c", f"import sys; sys.path.insert(0, {os.path.dirname(ELEMENT)!r}); import secretservice; print(secretservice.unlocked())"]
    for said, want in (("b true", "False"), ("b false", "True")):
        with open(os.path.join(tmp, "locked"), "w") as fh:
            fh.write(said + "\n")
        open(log, "w").close()
        got = subprocess.run(ask, env=env, capture_output=True, text=True, timeout=20)
        check(got.stdout.strip() == want, f"unlocked: {got.stdout.strip() or got.stderr[-200:]} with the keyring saying {said!r}")
        check(all(c.startswith("busctl") for c in open(log).read().splitlines()), "unlocked: ran secret-tool (it may ask to unlock)")

# your places (elements/scripts/privateplace.py) against a fake keyring that keeps items in a folder:
# put and get give the place back; config.json's text says "keyring" then, never the coordinates;
# without secret-tool a place stays in the text as it is
PLACES = os.path.join(ROOT, "elements", "scripts", "privateplace.py")
with tempfile.TemporaryDirectory() as tmp:
    store = os.path.join(tmp, "items")
    os.mkdir(store)
    fake = os.path.join(tmp, "secret-tool")
    with open(fake, "w") as fh:
        fh.write('#!/bin/sh\n'
                 f'S={store}\n'
                 'case "$1" in\n'
                 '  store) shift; while [ "${1#--}" != "$1" ]; do shift; done; cat > "$S/$2.$4" ;;\n'
                 '  lookup) [ -f "$S/$3.$5" ] && cat "$S/$3.$5" || exit 1 ;;\n'
                 '  clear) rm -f "$S/$3.$5" ;;\n'
                 'esac\n')
    os.chmod(fake, 0o755)
    env = dict(os.environ, PATH=tmp + os.pathsep + os.environ["PATH"])
    home = {"name": "Storgatan 1", "lat": 59.334567, "lon": 18.071234}

    def places(*args, stdin=""):
        r = subprocess.run([sys.executable, "-I", PLACES, *args], env=env, input=stdin, capture_output=True, text=True, timeout=20)
        return r.returncode, r.stdout

    import json
    check(places("put", "home", stdin=json.dumps(home))[0] == 0, "privateplace put: not kept in the keyring")
    code, out = places("get", "home", "5")
    check(code == 0 and json.loads(out or "null") == home, f"privateplace get: not the place put in ({out.strip()})")
    check(places("put", "secrets", stdin=json.dumps(home))[0] != 0, "privateplace: kept a key that isn't a place")
    check(places("put", "home", stdin='{"lat": 999, "lon": 0}')[0] != 0, "privateplace: kept a place off the globe")
    places("clear", "home")
    check(places("get", "home", "5")[0] == 1, "privateplace clear: still there")

    script = (f"import sys, os; sys.path.insert(0, {os.path.join(ROOT, 'elements', 'scripts')!r}); os.environ['PATH'] = sys.argv[1]\n"
              "import privateplace\n"
              "print(privateplace.save('{\\n    \"language\": \"sv\"\\n}\\n', 'home', {'name': 'x', 'lat': 59.334567, 'lon': 18.071234}))")
    kept = subprocess.run([sys.executable, "-c", script, env["PATH"]], capture_output=True, text=True, timeout=20).stdout
    check('"home": "keyring"' in kept and "59.33" not in kept, "privateplace.save: config.json's text holds the coordinates with a keyring there")
    plain = subprocess.run([sys.executable, "-c", script, "/nonexistent"], capture_output=True, text=True, timeout=20).stdout
    check("59.334567" in plain and '"keyring"' not in plain, "privateplace.save: without a keyring the place isn't kept in the text")
    # "location": "home": the bar's place is your home (one place, one keyring read)
    at_home = (f"import sys, json; sys.path.insert(0, {os.path.join(ROOT, 'elements', 'scripts')!r})\n"
               "import privateplace\n"
               "print(json.dumps(privateplace.load({'location': 'home', 'home': {'name': 'h', 'lat': 59.3, 'lon': 18.1}}, 'location')))")
    got = subprocess.run([sys.executable, "-c", at_home], capture_output=True, text=True, timeout=20).stdout.strip()
    check(got == '{"name": "h", "lat": 59.3, "lon": 18.1}', f'privateplace.load: "location": "home" isn\'t your home ({got})')

for f in fails:
    print("FAIL", f)
print("secretservice: ok" if not fails else f"{len(fails)} failures")
sys.exit(1 if fails else 0)
