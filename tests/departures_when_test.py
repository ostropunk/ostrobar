#!/usr/bin/env python3
"""A trip's time (--when, this computer's time) reaches each provider as the right moment, whatever
zone the computer is set to:

1. departures.py's when_in() gives the same moment in the provider's zone (a computer in Helsinki asking
   for 09:00 asks SL for 08:00 Stockholm time).
2. Every provider that reads --when makes it a moment with a zone (when_in, or astimezone() for an API
   that takes an offset): none sends this computer's hour as the provider's own.
    python3 tests/departures_when_test.py
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCRIPTS = os.path.join(ROOT, "pills", "departures", "scripts")
fails = []

# 1. run in another zone than the provider's
probe = ("import sys; sys.argv=['x']; sys.path.insert(0, %r); import departures as d; "
         "t = d.when_in('202612060900', 'Europe/Stockholm'); print(t.strftime('%%H:%%M %%Z'), int(t.timestamp()))") % SCRIPTS
for zone, want in [("Europe/Helsinki", "08:00"), ("Europe/Stockholm", "09:00"), ("UTC", "10:00"), ("America/New_York", "15:00")]:
    r = subprocess.run([sys.executable, "-c", probe], capture_output=True, text=True, env={**os.environ, "TZ": zone}, cwd=SCRIPTS)
    got = r.stdout.split()[0] if r.returncode == 0 and r.stdout else r.stderr.strip()[-200:]
    if got != want:
        fails.append(f"when_in: 09:00 on a computer in {zone} should be {want} in Stockholm, got {got}")

# 2. no provider reads --when as its own time
for f in sorted(os.listdir(os.path.join(SCRIPTS, "providers"))):
    if not f.endswith(".py"):
        continue
    src = open(os.path.join(SCRIPTS, "providers", f), encoding="utf-8").read()
    for m in re.finditer(r'strptime\(when, "%Y%m%d%H%M"\)(\.astimezone\(\))?', src):
        if not m.group(1):
            fails.append(f"providers/{f}: reads --when as the provider's own time (when_in(when, \"<its zone>\"))")

for f in fails:
    print("FAIL", f)
print("departures_when: " + ("ok" if not fails else f"{len(fails)} problem(s)"))
sys.exit(1 if fails else 0)
