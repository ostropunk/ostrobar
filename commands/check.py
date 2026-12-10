#!/usr/bin/env python3
"""What ostrobar needs that isn't installed: packages and fonts, from your config.

    python3 commands/check.py          what the pills on your bar, the apps that follow the theme,
                                       the automations and the theme's fonts need
    python3 commands/check.py --all    every pill in pills/, whether it's on the bar or not

Prints what's missing and how to install it; exit 1 if anything is. (The check itself is in
elements/scripts/needs.py, which the installer and the setups use too.)
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "elements" / "scripts"))
import needs  # noqa: E402

if __name__ == "__main__":
    sys.exit(needs.main())
