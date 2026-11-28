#!/usr/bin/env python3
"""Every Python script the bar or a pill runs can find what it imports (after the folder move,
mail.py looked for elements/python and couldn't start). Each script with --help (argparse) is run
once with it, as the bar runs them (python3 -I); an import error fails.
    python3 tests/imports_test.py
"""
import glob
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
files = sorted(glob.glob(os.path.join(ROOT, "pills/*/scripts/*.py")) + glob.glob(os.path.join(ROOT, "pills/*/scripts/providers/*.py"))
               + glob.glob(os.path.join(ROOT, "elements/scripts/*.py")) + glob.glob(os.path.join(ROOT, "commands/*.py"))
               + [os.path.join(ROOT, "theming/apply.py")])
bad, ran = [], 0
for f in files:
    src = open(f, encoding="utf-8").read()
    if "argparse" not in src or "__main__" not in src and "parse_args" not in src:
        continue
    ran += 1
    r = subprocess.run([sys.executable, "-I", f, "--help"], capture_output=True, text=True, timeout=30,
                       env=dict(os.environ, OSTROBAR_LANG="en"))
    out = r.stdout + r.stderr
    if "ModuleNotFoundError" in out or "ImportError" in out:
        bad.append(f"{os.path.relpath(f, ROOT)}: {out.strip().splitlines()[-1]}")
for b in bad:
    print(b)
print(f"{ran} scripts: " + ("all import" if not bad else f"{len(bad)} can't import"))
sys.exit(1 if bad else 0)
