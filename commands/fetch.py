#!/usr/bin/env python3
"""fastfetch with the ostrobar logo: the pill (docs/images/logo/), tilted, rolling about its long axis
in your theme's colours, until it settles with the name to the front.

    ostrobar fetch                       fastfetch, its logo the rolling pill
    ostrobar fetch --print               just the pill, still (for fastfetch's "logo": see below)
    ostrobar fetch --spin                just the pill, rolling
    ostrobar fetch -- --structure Title:OS:Kernel    anything after -- goes to fastfetch

    --theme everforest/light    a theme other than the bar's     --width 60    the pill's width (columns)
    --style blocks|ascii        half blocks (sharp) or characters --turns 1    how far it rolls
    --seconds 2.4               how long it rolls                --tilt 8 --yaw 22    the pose (degrees)

The pill is drawn in 24-bit colour (your terminal needs it: kitty, foot, alacritty, wezterm … do).
For a still logo in plain fastfetch:  ostrobar fetch --print > ~/.config/fastfetch/ostrobar.txt
and in fastfetch's config.jsonc:  "logo": {"type": "file-raw", "source": "~/.config/fastfetch/ostrobar.txt"}
(--print says the width and height fastfetch needs, on stderr).

Only python3; the pill itself is elements/scripts/pillart.py.
"""
import argparse
import math
import os
import shutil
import signal
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE / "elements" / "scripts"))
import configtext       # noqa: E402  JSON with // comments
from pillart import REST, Pill, lines     # noqa: E402  the pill itself

CONFIG = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "ostrobar" / "config.json"


# --- the theme ------------------------------------------------------------------------------------

def theme_name():
    for path in (CONFIG, HERE / "config.default.json"):
        try:
            name = configtext.loads(path.read_text()).get("theme")
        except (OSError, ValueError):
            continue
        if name:
            return name
    return "everforest/dark"


def load(name):
    path = HERE / "themes" / f"{name}.json"
    own = configtext.loads(path.read_text())
    parent = load(own["inherits"]) if own.get("inherits") else {}
    out = dict(parent)
    for k, v in own.items():
        out[k] = {**parent[k], **v} if isinstance(v, dict) and isinstance(parent.get(k), dict) else v
    return out


def colour(theme, key, depth=0):
    v = theme.get("colors", {}).get(key)
    if v is None:
        return (128, 128, 128)
    if v in theme.get("palette", {}):
        v = theme["palette"][v]
    elif v != key and v in theme.get("colors", {}) and depth < 4:
        return colour(theme, v, depth + 1)
    h = v.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


# --- the pill -------------------------------------------------------------------------------------

def ease(t):
    """Quick at first, slow to a stop."""
    return 1 - (1 - t) ** 3


def animate(pill, args, up, column):
    """Roll the pill where it's already drawn: `up` rows above the cursor, from `column`."""
    frames = max(2, int(args.seconds * 30))
    total = args.turns * 2 * math.pi
    out = sys.stdout
    out.write("\x1b[?25l")
    try:
        for i in range(frames + 1):
            start = time.monotonic()
            rows = lines(pill.frame(total * (ease(i / frames) - 1) + REST), args.style)
            buf = ["\x1b7", f"\x1b[{up}A" if up else ""]
            for row in rows:
                buf.append("\r" + (f"\x1b[{column}C" if column else "") + row + "\x1b[1B")
            buf.append("\x1b8")
            out.write("".join(buf))
            out.flush()
            time.sleep(max(0, 1 / 30 - (time.monotonic() - start)))
    finally:
        out.write("\x1b[?25h")
        out.flush()


def fetch(pill, args, extra):
    """Roll the pill, then fastfetch over it: the still pill where it stopped, the facts beside it.
    fastfetch takes this process's place (exec), so it sees your shell as its parent, not python."""
    still = lines(pill.frame(REST), args.style)
    if not shutil.which("fastfetch"):
        print("ostrobar fetch: fastfetch isn't installed (sudo pacman -S fastfetch); the pill alone:", file=sys.stderr)
        print("\n".join(still))
        return
    logo = Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp") / f"ostrobar-fetch-{os.getuid()}.txt"
    logo.write_text("\n".join(still) + "\n")
    pad_top, pad_left = 1, 2
    if sys.stdout.isatty() and args.seconds > 0 and len(still) + pad_top < shutil.get_terminal_size().lines:
        sys.stdout.write("\n" * pad_top + "".join(" " * pad_left + row + "\n" for row in still))
        animate(pill, args, len(still), pad_left)
        sys.stdout.write(f"\x1b[{len(still) + pad_top}A\r")
        sys.stdout.flush()
    os.execvp("fastfetch", ["fastfetch", "--logo-type", "file-raw", "--logo", str(logo),
                            "--logo-width", str(pill.w), "--logo-height", str(len(still)),
                            "--logo-padding-top", str(pad_top), "--logo-padding-left", str(pad_left), *extra])


def main():
    argv = sys.argv[1:]
    extra = argv[argv.index("--") + 1:] if "--" in argv else []
    argv = argv[:argv.index("--")] if "--" in argv else argv
    ap = argparse.ArgumentParser(prog="ostrobar fetch", description=__doc__.split("\n\n")[0])
    ap.add_argument("--theme", default=None)
    ap.add_argument("--width", type=int, default=60)
    ap.add_argument("--style", choices=["blocks", "ascii"], default="blocks")
    ap.add_argument("--turns", type=float, default=1.0)
    ap.add_argument("--seconds", type=float, default=2.4)
    ap.add_argument("--tilt", type=float, default=8)
    ap.add_argument("--yaw", type=float, default=22)
    ap.add_argument("--print", action="store_true", dest="still")
    ap.add_argument("--spin", action="store_true")
    args = ap.parse_args(argv)
    try:
        theme = load(args.theme or theme_name())
    except (OSError, ValueError) as e:
        sys.exit(f"ostrobar fetch: no theme {args.theme or theme_name()!r} ({e})")
    pill = Pill(lambda k: colour(theme, k), max(16, args.width), args.tilt, args.yaw, args.style == "ascii")
    signal.signal(signal.SIGINT, lambda *_: (sys.stdout.write("\x1b[?25h\n"), sys.exit(130)))
    if args.still:
        rows = lines(pill.frame(REST), args.style)
        print("\n".join(rows))
        print(f'"width": {pill.w}, "height": {len(rows)}', file=sys.stderr)
    elif args.spin:
        rows = lines(pill.frame(REST), args.style)
        print("\n".join(rows))
        animate(pill, args, len(rows), 0)
    else:
        fetch(pill, args, extra)


if __name__ == "__main__":
    main()
