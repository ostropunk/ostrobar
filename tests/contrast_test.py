#!/usr/bin/env python3
"""What ostrobar promises about readable text (docs/how-to/accessibility.md), checked with
devtools/contrast.py. A theme's own palette is kept as its makers chose it, so not every theme
passes on its own; the promises are:
  - with config.json's "contrast": "readable", every theme's text is WCAG AA (≥ 4.5:1) on the
    surfaces it's drawn on
  - the High contrast themes are, without it
    python3 tests/contrast_test.py
"""
import os
import subprocess
import sys

TOOL = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "devtools", "contrast.py")
CASES = [("every theme, readable", ["--strict", "--readable"]),
         ("highcontrast/dark", ["--strict", "highcontrast/dark"]),
         ("highcontrast/light", ["--strict", "highcontrast/light"])]

failed = 0
for name, args in CASES:
    r = subprocess.run([sys.executable, "-I", TOOL, *args], capture_output=True, text=True)
    if r.returncode:
        failed += 1
        print(f"✗ {name}:\n{r.stdout[-1500:]}")
print("all passed" if not failed else f"{failed} of {len(CASES)} failed")
sys.exit(1 if failed else 0)
