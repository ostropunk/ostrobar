#!/usr/bin/env python3
"""The bar's windows aren't animated as they resize (elements/Compositor.qml): every layer namespace
in Bar.qml (the bar's window and its popups' window, which grow while something may open) is in
Compositor.stillLayers, and every adapter in elements/compositor/ is loaded by Compositor.qml.

Fails when a window is added to Bar.qml without being listed (it would blink on Hyprland), or an
adapter file is never loaded.
    python3 tests/compositor_test.py
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


def main():
    bar, comp = read("Bar.qml"), read("elements/Compositor.qml")
    fails = []
    names = re.findall(r'WlrLayershell\.namespace:\s*"([^"]+)"', bar)
    if not names:
        fails.append("Bar.qml: no WlrLayershell.namespace found (the test needs updating)")
    m = re.search(r'stillLayers:\s*\[([^\]]*)\]', comp)
    still = re.findall(r'"([^"]+)"', m.group(1)) if m else []
    if not m:
        fails.append("elements/Compositor.qml: no stillLayers list")
    for n in names:
        if n not in still:
            fails.append(f'Bar.qml\'s window "{n}" is not in Compositor.stillLayers')
    folder = os.path.join(ROOT, "elements", "compositor")
    for f in sorted(os.listdir(folder)):
        if f.endswith("Adapter.qml") and not re.search(rf'\b{f[:-4]}\s*\{{', comp):
            fails.append(f"elements/compositor/{f} is never loaded in Compositor.qml")
    for x in fails:
        print("FAIL", x)
    print(f"{len(names)} bar windows, {len(still)} still layers, {'ok' if not fails else 'FAILED'}")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
