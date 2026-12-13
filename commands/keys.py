#!/usr/bin/env python3
"""Your keys file (~/.config/ostrobar/keys.json): which key does what on the bar.

    python3 commands/keys.py [check]     what's wrong in it: a key in two actions, a key or action the
                                         bar doesn't know, a Hyprland bind taking the key first
    python3 commands/keys.py vim on|off  vim's h / j / k / l as the arrows
    python3 commands/keys.py hyprland    the bar's Hyprland binds (Super+B …): the line in hyprland.lua
                                         that loads them, and binds of the bar's there moved over (asked)
    python3 commands/keys.py set PART ACTION '["Super+n"]'   an action's keys (as ⚙ → Keyboard shortcuts)
    python3 commands/keys.py path        where it is

(The work is in elements/scripts/keys.py, which the bar runs too.)
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "elements" / "scripts"))
import keys  # noqa: E402

if __name__ == "__main__":
    if sys.argv[1:2] == ["hyprland"]:
        import install  # noqa: E402  (the installer's step, as it asks there)
        install.bar_binds(False)
        sys.exit(0)
    sys.exit(keys.main(sys.argv[1:] or ["check"]))
